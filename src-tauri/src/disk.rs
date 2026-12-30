//! Files read and written off the main thread, so a slow disk or a network folder never stops the
//! windows. Two things held by themselves while it was all done on that thread, and are kept here:
//! writes happen one after the other, in the order they were asked for (a save's check for a change
//! on disk and its write are one step), and Kairo does not end in the middle of one.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// How long Kairo waits, when it ends, for writes that are still going on.
const LAST_WRITES: Duration = Duration::from_secs(20);

/// Give a large buffer back to the system when it is freed. glibc raises this limit to the size of what was freed last,
/// up to 32 MB, and keeps what is under it: each thread that read a large file kept as much (OCU-87). A limit set by
/// hand stays. Called once, at the start.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn return_large_buffers() {
    // SAFETY: takes two numbers and changes a setting of the allocator, under its own lock.
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, 1024 * 1024) };
}

/// Read something from disk, on a thread where waiting is allowed.
pub async fn read<T, E>(f: impl FnOnce() -> Result<T, E> + Send + 'static) -> Result<T, E>
where
    T: Send + 'static,
    E: From<String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| E::from(e.to_string()))?
}

/// Writes that follow each other. Documents have one, backups another: a slow folder must not
/// keep the backups waiting.
pub struct Lane {
    /// Fair: who asked first goes first.
    turn: tokio::sync::Mutex<()>,
    going: Mutex<usize>,
    none: Condvar,
}

pub static SAVES: Lane = Lane::new();
pub static BACKUPS: Lane = Lane::new();

/// Counts a write from when it is asked for until it is over, also when it fails.
struct Going(&'static Lane);

impl Drop for Going {
    fn drop(&mut self) {
        let mut n = self.0.going.lock().unwrap_or_else(|e| e.into_inner());
        *n -= 1;
        if *n == 0 {
            self.0.none.notify_all();
        }
    }
}

impl Lane {
    pub const fn new() -> Self {
        Self { turn: tokio::sync::Mutex::const_new(()), going: Mutex::new(0), none: Condvar::new() }
    }

    /// Run `f` after every write asked for before it.
    pub async fn write<T, E>(&'static self, f: impl FnOnce() -> Result<T, E> + Send + 'static) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<String> + Send + 'static,
    {
        *self.going.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        let going = Going(self);
        let turn = self.turn.lock().await;
        // Both go into the thread: a caller that is gone does not let the next write in early.
        tauri::async_runtime::spawn_blocking(move || {
            let _held = (turn, going);
            f()
        })
        .await
        .map_err(|e| E::from(e.to_string()))?
    }

    /// Wait until nothing is being written, `limit` at most. Says whether that came.
    fn settle(&self, limit: Duration) -> bool {
        let n = self.going.lock().unwrap_or_else(|e| e.into_inner());
        let (n, _) = self.none.wait_timeout_while(n, limit, |n| *n > 0).unwrap_or_else(|e| e.into_inner());
        *n == 0
    }
}

/// Kairo is ending: let the writes finish.
pub fn finish() {
    SAVES.settle(LAST_WRITES);
    BACKUPS.settle(LAST_WRITES);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    #[test]
    fn a_large_buffer_goes_back_to_the_system_each_time() {
        return_large_buffers();
        // SAFETY: only reads the allocator's own counts.
        let mapped = || unsafe { libc::mallinfo2() }.hblkhd;
        // Freeing the first one raises glibc's own limit: the second would come out of what it keeps.
        for _ in 0..2 {
            let before = mapped();
            let buf = std::hint::black_box(vec![1u8; 24 << 20]);
            assert!(mapped() >= before + (20 << 20), "{} then {}", before, mapped());
            drop(buf);
        }
    }

    fn lane() -> &'static Lane {
        Box::leak(Box::new(Lane::new()))
    }

    #[test]
    fn writes_keep_the_order_they_were_asked_in() {
        let lane = lane();
        let seen = Arc::new(Mutex::new(Vec::new()));
        tauri::async_runtime::block_on(async {
            let all: Vec<_> = (0..40u64)
                .map(|i| {
                    let seen = seen.clone();
                    Box::pin(lane.write(move || {
                        // The first ones are the slowest.
                        std::thread::sleep(Duration::from_millis((40 - i) / 8));
                        seen.lock().unwrap().push(i);
                        Ok::<_, String>(())
                    }))
                })
                .collect();
            for f in futures_in_order(all).await {
                f.unwrap();
            }
        });
        assert_eq!(*seen.lock().unwrap(), (0..40).collect::<Vec<_>>());
    }

    /// Every future asked once in turn, then waited for: as the runtime starts commands.
    async fn futures_in_order<F: std::future::Future + Unpin>(mut all: Vec<F>) -> Vec<F::Output> {
        let mut out: Vec<Option<F::Output>> = all.iter().map(|_| None).collect();
        std::future::poll_fn(|cx| {
            for (f, o) in all.iter_mut().zip(out.iter_mut()) {
                if o.is_none() {
                    if let std::task::Poll::Ready(v) = std::pin::Pin::new(f).poll(cx) {
                        *o = Some(v);
                    }
                }
            }
            if out.iter().all(Option::is_some) { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }
        })
        .await;
        out.into_iter().flatten().collect()
    }

    #[test]
    fn ending_waits_for_a_write_and_not_for_ever() {
        let lane = lane();
        assert!(lane.settle(Duration::ZERO), "nothing to wait for");
        let (started, on) = std::sync::mpsc::channel();
        let write = tauri::async_runtime::spawn(lane.write(move || {
            started.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            Ok::<_, String>(())
        }));
        on.recv().unwrap();
        assert!(!lane.settle(Duration::from_millis(20)), "it is still being written");
        assert!(lane.settle(Duration::from_secs(10)));
        tauri::async_runtime::block_on(write).unwrap().unwrap();
    }

    #[test]
    fn a_write_that_fails_or_breaks_lets_the_next_one_in() {
        let lane = lane();
        tauri::async_runtime::block_on(async {
            assert_eq!(lane.write(|| Err::<(), _>("no".to_string())).await, Err("no".to_string()));
            assert!(lane.write(|| -> Result<(), String> { panic!("made to break") }).await.is_err());
            assert_eq!(lane.write(|| Ok::<_, String>(3)).await, Ok(3));
        });
        assert!(lane.settle(Duration::ZERO));
    }
}
