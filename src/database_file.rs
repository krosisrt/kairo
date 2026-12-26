//! SQLite files in the list (docs/one-app/PLAN.md §9): known by their first bytes, never read further.
//!
//! In the app a database tab may have the file open, and closing any handle on a file drops every
//! lock the program holds on it (POSIX): SQLite's own too. So whatever here opens a file that may be
//! a database does it through [`while_free`], which leaves one alone that a tab has.

use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

/// The names SQLite files go by. Which types are listed is the user's list (`allowed_extensions`).
pub const EXTENSIONS: &[&str] = &["db", "sqlite", "sqlite3", "db3"];

/// What every SQLite 3 file starts with.
pub const SIGNATURE: &[u8; 16] = b"SQLite format 3\0";

/// Named like a SQLite file.
pub fn has_name(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// What SQLite keeps beside a database while it is written: `notes.db-wal`, `-shm`, `-journal`.
pub fn is_companion(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    ["-wal", "-shm", "-journal"].iter().any(|end| name.strip_suffix(end).is_some_and(|db| has_name(Path::new(db))))
}

/// Runs the work unless this program has the file open as a database; true when it ran. A tab that
/// opens the file meanwhile waits for it.
pub type Guard = fn(&Path, &mut dyn FnMut()) -> bool;
static GUARD: OnceLock<Guard> = OnceLock::new();

/// The app's guard, set once at start. Without one nothing is ever open as a database.
pub fn set_guard(guard: Guard) {
    let _ = GUARD.set(guard);
}

/// Runs `f`, which opens the file, unless it is open as a database here.
pub fn while_free<T>(path: &Path, f: impl FnOnce() -> T) -> Option<T> {
    let (mut f, mut out) = (Some(f), None);
    let mut work = || out = f.take().map(|f| f());
    match GUARD.get() {
        Some(guard) => {
            guard(path, &mut work);
        }
        None => work(),
    }
    out
}

/// Whether this program has the file open as a database.
pub fn in_use(path: &Path) -> bool {
    while_free(path, || ()).is_none()
}

/// Whether the file starts as a SQLite file does.
pub fn is_database(path: &Path) -> bool {
    while_free(path, || signed(path)).unwrap_or(true)
}

/// Whether a search in files leaves this one alone, unread.
pub fn is_left_alone(path: &Path) -> bool {
    if has_name(path) { is_database(path) } else { is_companion(path) || in_use(path) }
}

fn signed(path: &Path) -> bool {
    let mut start = [0u8; 16];
    // A pipe named like one would wait for ever.
    path.is_file() && std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && &start == SIGNATURE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_by_name_and_first_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str, bytes: &[u8]| {
            let p = dir.path().join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        assert!(is_database(&at("a.db", b"SQLite format 3\0 and the rest")));
        assert!(!is_database(&at("thumbs.db", b"\xd0\xcf\x11\xe0 something else entirely")));
        assert!(!is_database(&at("empty.db", b"")));
        assert!(!is_database(&dir.path().join("none.db")));
        for name in ["x.db", "x.SQLite", "x.sqlite3", "x.db3"] {
            assert!(has_name(Path::new(name)), "{name}");
        }
        assert!(!has_name(Path::new("x.dbf")) && !has_name(Path::new("db")));
    }

    #[test]
    fn what_sqlite_keeps_beside_it() {
        for name in ["n.db-wal", "n.db-shm", "n.sqlite-journal"] {
            assert!(is_companion(Path::new(name)), "{name}");
        }
        for name in ["n.db", "notes-wal", "a.txt-wal"] {
            assert!(!is_companion(Path::new(name)), "{name}");
        }
    }
}
