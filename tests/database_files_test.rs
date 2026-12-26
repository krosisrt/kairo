//! SQLite files in the index (docs/one-app/PLAN.md §9): listed by their first bytes, never read.

use oculus::{config::IndexConfig, db, indexer};
use std::path::{Path, PathBuf};

fn made(path: &Path) -> rusqlite::Connection {
    let c = rusqlite::Connection::open(path).unwrap();
    c.execute_batch("pragma journal_mode = wal; create table notes (a); insert into notes values ('needleword')").unwrap();
    c
}

fn listed(conn: &rusqlite::Connection) -> Vec<(String, String, bool)> {
    let mut st = conn
        .prepare("SELECT f.path, f.file_kind, EXISTS (SELECT 1 FROM file_index WHERE rowid = f.id AND file_index MATCH 'needleword') FROM files f ORDER BY f.path")
        .unwrap();
    let name = |p: String| Path::new(&p).file_name().unwrap().to_string_lossy().into_owned();
    st.query_map([], |r| Ok((name(r.get(0)?), r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
}

struct Files {
    _dir: tempfile::TempDir,
    root: PathBuf,
    conn: rusqlite::Connection,
}

fn files() -> Files {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("notes");
    std::fs::create_dir(&root).unwrap();
    let conn = db::open(&dir.path().join("index.db")).unwrap();
    Files { root, conn, _dir: dir }
}

#[test]
fn listed_by_signature_with_nothing_of_what_they_hold() {
    let mut f = files();
    let open = made(&f.root.join("shop.db"));
    assert!(f.root.join("shop.db-wal").exists() && f.root.join("shop.db-shm").exists());
    std::fs::write(f.root.join("thumbs.db"), b"\xd0\xcf\x11\xe0 needleword").unwrap();
    std::fs::write(f.root.join("empty.sqlite"), b"").unwrap();
    std::fs::write(f.root.join("a.md"), "needleword").unwrap();
    indexer::index_folder(&mut f.conn, &f.root, &IndexConfig::default()).unwrap();
    assert_eq!(listed(&f.conn), [("a.md".into(), "note".into(), true), ("shop.db".into(), "database".into(), false)]);
    drop(open);
}

#[test]
fn a_busy_one_makes_no_work_until_it_goes() {
    let mut f = files();
    let cfg = IndexConfig::default();
    let p = f.root.join("shop.db");
    let open = made(&p);
    indexer::index_folder(&mut f.conn, &f.root, &cfg).unwrap();
    let size = |c: &rusqlite::Connection| c.query_row("SELECT size FROM files WHERE file_kind = 'database'", [], |r| r.get::<_, i64>(0)).unwrap();
    let before = size(&f.conn);
    open.execute_batch("insert into notes select randomblob(200000); pragma wal_checkpoint(truncate)").unwrap();
    // A file beside it, new: were the folder walked for the database, it would be found.
    std::fs::write(f.root.join("later.md"), "x").unwrap();
    indexer::index_paths(&mut f.conn, std::slice::from_ref(&f.root), std::slice::from_ref(&p), &cfg).unwrap();
    assert_eq!((size(&f.conn), listed(&f.conn).len()), (before, 1));
    // The next look at everything has them.
    indexer::index_folder(&mut f.conn, &f.root, &cfg).unwrap();
    assert!(size(&f.conn) > before);
    assert_eq!(listed(&f.conn).len(), 2);
    drop(open);
    std::fs::remove_file(&p).unwrap();
    indexer::index_paths(&mut f.conn, std::slice::from_ref(&f.root), &[p], &cfg).unwrap();
    assert_eq!(listed(&f.conn).len(), 1);
}

#[test]
fn a_search_in_a_folder_leaves_them_alone() {
    let f = files();
    let _open = made(&f.root.join("shop.db"));
    for name in ["shop.db", "shop.db-wal", "shop.db-shm"] {
        assert!(oculus::database_file::is_left_alone(&f.root.join(name)), "{name}");
    }
    std::fs::write(f.root.join("words.db"), "a list of words").unwrap();
    assert!(!oculus::database_file::is_left_alone(&f.root.join("words.db")));
}
