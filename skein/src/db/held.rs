//! The SQLite files open here, so nothing else in the program opens one meanwhile.
//!
//! A lock on a file (POSIX) belongs to the whole program, and closing any handle on that file drops
//! it: were the index to look into a database a tab has open, SQLite's locks on it would be gone
//! without a word, and another program could write over what the tab commits.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};

/// A file whatever its path: its disk and its number there.
pub(super) type Identity = (u64, u64);

pub(super) fn identity(m: &std::fs::Metadata) -> Identity {
    use std::os::unix::fs::MetadataExt;
    (m.dev(), m.ino())
}

struct Files {
    /// Open as a database, and by how many.
    held: BTreeMap<Identity, usize>,
    /// Being read by [`while_free`].
    read: BTreeSet<Identity>,
}

static FILES: Mutex<Files> = Mutex::new(Files { held: BTreeMap::new(), read: BTreeSet::new() });
static READ: Condvar = Condvar::new();
static OWN: OnceLock<PathBuf> = OnceLock::new();

fn files() -> MutexGuard<'static, Files> {
    FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A file open as a database, until dropped: after its connections.
pub(super) struct Held(pub(super) Identity);

impl Held {
    /// Waits for whoever is reading the file.
    pub(super) fn new(id: Identity) -> Held {
        let mut f = files();
        *f.held.entry(id).or_default() += 1;
        while f.read.contains(&id) {
            f = READ.wait(f).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        Held(id)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut f = files();
        if let Some(n) = f.held.get_mut(&self.0) {
            *n -= 1;
            if *n == 0 {
                f.held.remove(&self.0);
            }
        }
    }
}

/// The app's own folder: its databases are always in use, and are never written from a tab.
pub fn keep_own(folder: &Path) {
    let _ = OWN.set(folder.canonicalize().unwrap_or_else(|_| folder.into()));
}

pub(super) fn is_own(path: &Path) -> bool {
    // A file not there yet: its folder decides.
    let in_folder = || Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?));
    OWN.get().is_some_and(|d| path.canonicalize().ok().or_else(in_folder).unwrap_or_else(|| path.into()).starts_with(d))
}

/// Runs `f`, which opens and closes the file, unless it is open as a database here; true when it
/// ran. Two readers of one file go one after the other.
pub fn while_free(path: &Path, f: &mut dyn FnMut()) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // What SQLite keeps beside a database has locks too.
    let of = ["-wal", "-shm", "-journal"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(&name);
    if of.ends_with(".db") && is_own(path) {
        return false;
    }
    let Ok(m) = std::fs::metadata(path.with_file_name(of)) else {
        f();
        return true;
    };
    let id = identity(&m);
    let mut now = files();
    loop {
        if now.held.contains_key(&id) {
            return false;
        }
        if now.read.insert(id) {
            break;
        }
        now = READ.wait(now).unwrap_or_else(std::sync::PoisonError::into_inner);
    }
    drop(now);
    struct Done(Identity);
    impl Drop for Done {
        fn drop(&mut self) {
            files().read.remove(&self.0);
            READ.notify_all();
        }
    }
    let _done = Done(id);
    f();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_open_as_a_database_is_left_alone_until_its_last_tab_closes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.db");
        std::fs::write(&p, "x").unwrap();
        let ran = |p: &Path| {
            let mut n = 0;
            assert_eq!(while_free(p, &mut || n += 1), n == 1);
            n == 1
        };
        assert!(ran(&p) && ran(&dir.path().join("none.db")));
        let id = identity(&std::fs::metadata(&p).unwrap());
        let (one, two) = (Held::new(id), Held::new(id));
        let link = dir.path().join("link.db");
        std::os::unix::fs::symlink(&p, &link).unwrap();
        assert!(!ran(&p) && !ran(&link) && !ran(&dir.path().join("a.db-shm")));
        drop(one);
        assert!(!ran(&p));
        drop(two);
        assert!(ran(&p));
    }

    #[test]
    fn opening_waits_for_a_reader() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.db");
        std::fs::write(&p, "x").unwrap();
        let id = identity(&std::fs::metadata(&p).unwrap());
        let mut opening = None;
        while_free(&p, &mut || {
            let t = std::thread::spawn(move || drop(Held::new(id)));
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert!(!t.is_finished());
            opening = Some(t);
        });
        opening.unwrap().join().unwrap();
        assert!(files().held.is_empty() || !files().held.contains_key(&id));
    }
}
