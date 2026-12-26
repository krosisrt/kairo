use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use anyhow::Result;
use notify_debouncer_mini::{new_debouncer, notify::RecursiveMode, DebounceEventResult, DebouncedEventBatch};

use crate::config::IndexConfig;
use crate::exclude::ExcludeSet;
use crate::db;
use crate::indexer;

/// Duration to wait after the last event before triggering a re-index.
const DEBOUNCE: Duration = Duration::from_secs(2);

/// How long to wait before trying again to watch a folder that couldn't be.
const WATCH_RETRY: Duration = Duration::from_secs(30);

/// Watch all indexed folders and incrementally re-index on any change.
///
/// Runs until the process is interrupted (Ctrl+C).
/// Uses FSEvents on macOS via the `notify` crate, debounced to avoid
/// hammering the database during rapid writes (e.g. log rotation).
pub fn watch(cfg: &IndexConfig) -> Result<()> {
    let db_path = crate::config::db_path()?;
    let mut conn = db::open(&db_path)?;

    // Load the set of tracked root folders.
    let roots: Vec<PathBuf> = {
        let mut stmt = conn.prepare("SELECT path FROM indexed_folders")?;
        let result: Vec<PathBuf> = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .map(PathBuf::from)
            .collect();
        result
    };

    if roots.is_empty() {
        say!("No indexed folders found. Use `oculus index <folder>` first.");
        return Ok(());
    }

    say!("Watching {} folder(s) for changes (Ctrl+C to stop):", roots.len());
    for r in &roots {
        say!("  {}", r.display());
    }

    let (tx, rx) = std::sync::mpsc::channel();
    let mut debouncer = new_debouncer(DEBOUNCE, tx)?;

    for root in &roots {
        debouncer
            .watcher()
            .watch(root, RecursiveMode::Recursive)?;
    }

    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(events)) => {
                let paths = changed_paths(events, &rx, &roots, cfg);
                if paths.is_empty() {
                    continue;
                }
                match indexer::index_paths(&mut conn, &roots, &paths, cfg) {
                    Ok(changes) if !changes.is_empty() => say!(
                        "{} file(s) updated, {} removed.",
                        changes.upserted.len(),
                        changes.removed.len()
                    ),
                    Ok(_) => {}
                    Err(e) => say_err!("Error re-indexing: {e}"),
                }
            }
            Ok(Err(e)) => {
                say_err!("Watch error: {:?}", e);
            }
            // Timeout — just loop and keep watching.
            Err(RecvTimeoutError::Timeout) => {}
            // Channel closed — notify was dropped, exit.
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    // Channel closed — notify was dropped, exit.
    Ok(())
}

// ---------------------------------------------------------------------------
// Tauri / GUI helper
// ---------------------------------------------------------------------------

/// Spawn a background thread that watches the indexed folders and reports the
/// paths that changed — it doesn't index them itself, so a GUI can feed them to
/// its own indexing worker (one writer, changes applied in order).
///
/// `roots` is asked again every second, so folders added or removed after
/// launch are watched or dropped (a watcher that captured them once at
/// startup never saw a folder added later, and none at all when the app
/// started with no folders). One that is missing, or can't be watched, is tried
/// again, and reported whole once it is watched. `cfg` likewise supplies the current settings.
pub fn spawn<R, C, F>(roots: R, cfg: C, on_change: F)
where
    R: Fn() -> Vec<PathBuf> + Send + 'static,
    C: Fn() -> IndexConfig + Send + 'static,
    F: Fn(Vec<PathBuf>) + Send + 'static,
{
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel::<DebounceEventResult>();
        let Ok(mut debouncer) = new_debouncer(DEBOUNCE, tx) else { return };
        let mut watched: HashSet<PathBuf> = HashSet::new();
        // Folders that should be watched but aren't, and when to try again.
        let mut waiting: HashMap<PathBuf, Instant> = HashMap::new();

        loop {
            let wanted: HashSet<PathBuf> = roots().into_iter().collect();
            waiting.retain(|p, _| wanted.contains(p));
            // No longer indexed, or gone (an unplugged drive): a folder that
            // comes back needs a new watch.
            let gone: Vec<PathBuf> =
                watched.iter().filter(|p| !wanted.contains(*p) || !p.is_dir()).cloned().collect();
            for path in gone {
                let _ = debouncer.watcher().unwatch(&path);
                watched.remove(&path);
                if wanted.contains(&path) {
                    waiting.insert(path, Instant::now());
                }
            }
            for new in wanted.difference(&watched).cloned().collect::<Vec<_>>() {
                if !new.is_dir() {
                    waiting.entry(new).or_insert_with(Instant::now);
                    continue;
                }
                if waiting.get(&new).is_some_and(|at| *at > Instant::now()) {
                    continue;
                }
                match debouncer.watcher().watch(&new, RecursiveMode::Recursive) {
                    Ok(()) => {
                        // What changed in it before the watch began was missed.
                        if waiting.remove(&new).is_some() {
                            on_change(vec![new.clone()]);
                        }
                        watched.insert(new);
                    }
                    Err(e) => {
                        say_err!("cannot watch {}: {e}", new.display());
                        waiting.insert(new, Instant::now() + WATCH_RETRY);
                    }
                }
            }

            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(Ok(events)) => {
                    let paths = changed_paths(events, &rx, &watched.iter().cloned().collect::<Vec<_>>(), &cfg());
                    if !paths.is_empty() {
                        on_change(paths);
                    }
                }
                Ok(Err(_)) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
}

/// The distinct paths behind a batch of events — plus anything that queued
/// behind it (a burst of writes, from a build or a checkout, otherwise arrives
/// as one batch per debounce window) — minus those in ignored places.
///
/// When the system says it dropped events, no path can be trusted to be all that changed: the
/// watched folders themselves, for a scan of each.
fn changed_paths(
    events: DebouncedEventBatch,
    rx: &std::sync::mpsc::Receiver<DebounceEventResult>,
    roots: &[PathBuf],
    cfg: &IndexConfig,
) -> Vec<PathBuf> {
    let mut paths: HashSet<PathBuf> = HashSet::new();
    let mut missed = false;
    let mut next = Some(events);
    while let Some(batch) = next {
        match batch {
            DebouncedEventBatch::Events(events) => paths.extend(events.into_iter().map(|e| e.path)),
            DebouncedEventBatch::Rescan => missed = true,
            _ => {}
        }
        next = rx.try_recv().ok().and_then(|r| r.ok());
    }
    if missed {
        return roots.to_vec();
    }
    let excludes = ExcludeSet::new(roots, &cfg.ignore_patterns);
    paths.retain(|p| !is_ignored(p, cfg, &excludes));
    paths.into_iter().collect()
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// True when `path` matches one of the configured ignore patterns.
///
/// Without this the watcher re-indexes on churn it would then throw away: a
/// `cargo build` writing thousands of files under an ignored `target/` used to
/// trigger a full rescan of the containing folder, over and over.
fn is_ignored(path: &std::path::Path, cfg: &IndexConfig, excludes: &ExcludeSet) -> bool {
    // Built-in directory skips (target/, node_modules/, .git/, …) — always on,
    // so a build rewriting an ignored tree doesn't wake a rescan the indexer
    // would then throw away.
    if path
        .components()
        .any(|c| crate::file_utils::is_ignored_dir(&c.as_os_str().to_string_lossy()))
    {
        return true;
    }
    // Written all the time beside a database in use, and never listed.
    if crate::database_file::is_companion(path) {
        return true;
    }
    !cfg.ignore_patterns.is_empty() && excludes.covers_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify_debouncer_mini::{DebouncedEvent, DebouncedEventKind};

    fn event(path: &str) -> DebouncedEvent {
        DebouncedEvent::new(PathBuf::from(path), DebouncedEventKind::Any)
    }

    #[test]
    fn dropped_events_ask_for_a_scan_of_every_folder() {
        let roots = [PathBuf::from("/a"), PathBuf::from("/b")];
        let cfg = IndexConfig::default();
        let (tx, rx) = std::sync::mpsc::channel::<DebounceEventResult>();
        let one = || DebouncedEventBatch::Events(vec![event("/a/x.md"), event("/a/target/y.md")]);
        assert_eq!(changed_paths(one(), &rx, &roots, &cfg), vec![PathBuf::from("/a/x.md")]);
        let busy = DebouncedEventBatch::Events(vec![event("/a/n.db-wal"), event("/a/n.db-shm"), event("/a/n.db")]);
        assert_eq!(changed_paths(busy, &rx, &roots, &cfg), vec![PathBuf::from("/a/n.db")]);
        // Also when it is only what queued behind the first batch.
        tx.send(Ok(DebouncedEventBatch::Rescan)).unwrap();
        assert_eq!(changed_paths(one(), &rx, &roots, &cfg), roots.to_vec());
    }
}
