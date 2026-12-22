//! The sidebar's Recent section: the newest files by creation date.

use std::path::{Path, PathBuf};
use std::time::Duration;

use oculus::{config::IndexConfig, db, indexer, recent};
use tempfile::TempDir;

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    conn: rusqlite::Connection,
}

/// `files` written one after the other, then indexed.
fn fixture(files: &[&str]) -> Fixture {
    let dir = TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let ws = root.join("home");
    for f in files {
        let p = ws.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "text").unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut conn = db::open(&root.join("index.db")).unwrap();
    indexer::index_folder(&mut conn, &ws, &IndexConfig::default()).unwrap();
    Fixture { _dir: dir, root: ws, conn }
}

impl Fixture {
    fn newest(&self, folders: &[&str], repos: bool, limit: usize) -> (Vec<String>, Vec<String>) {
        let folders: Vec<String> = folders.iter().map(|f| f.to_string()).collect();
        let r = recent::newest(&self.conn, &folders, Some(&self.root), repos, limit).unwrap();
        let rel = |p: &str| Path::new(p).strip_prefix(&self.root).unwrap().to_string_lossy().into_owned();
        (r.files.iter().map(|f| rel(&f.path)).collect(), r.empty)
    }
}

#[test]
fn newest_first_only_from_the_folders_asked_for() {
    let f = fixture(&["Downloads/a.md", "Documents/b.md", "Other/c.md", "Downloads/sub/d.txt"]);
    let (files, empty) = f.newest(&["~/Downloads", "~/Documents"], false, 8);
    assert_eq!(files, ["Downloads/sub/d.txt", "Documents/b.md", "Downloads/a.md"]);
    assert!(empty.is_empty());
    assert_eq!(f.newest(&["~/Downloads", "~/Documents"], false, 1).0, ["Downloads/sub/d.txt"]);
}

#[test]
fn a_changed_file_is_not_a_new_one() {
    let f = fixture(&["Documents/old.md", "Documents/new.md"]);
    std::fs::write(f.root.join("Documents/old.md"), "changed since").unwrap();
    assert_eq!(f.newest(&["~/Documents"], false, 8).0, ["Documents/new.md", "Documents/old.md"]);
}

#[test]
fn repositories_are_left_out_unless_asked_for_or_chosen() {
    let f = fixture(&["Documents/note.md", "Documents/dev/app/README.md", "Documents/dev/app/docs/x.md", "Documents/wt/y.md"]);
    std::fs::create_dir_all(f.root.join("Documents/dev/app/.git")).unwrap();
    // A worktree's .git is a file.
    std::fs::write(f.root.join("Documents/wt/.git"), "gitdir: elsewhere").unwrap();
    assert_eq!(f.newest(&["~/Documents"], false, 8).0, ["Documents/note.md"]);
    assert_eq!(f.newest(&["~/Documents"], true, 8).0.len(), 4);
    // The repository itself is the folder chosen.
    assert_eq!(
        f.newest(&["~/Documents/dev/app"], false, 8).0,
        ["Documents/dev/app/docs/x.md", "Documents/dev/app/README.md"]
    );
}

#[test]
fn overlapping_folders_list_a_file_once_and_deleted_files_are_gone() {
    let f = fixture(&["Documents/a.md", "Documents/sub/b.md"]);
    let full = f.root.join("Documents/sub").to_string_lossy().into_owned();
    assert_eq!(f.newest(&["~/Documents", &full], false, 8).0, ["Documents/sub/b.md", "Documents/a.md"]);
    // Still in the index until the watcher has seen it go.
    std::fs::remove_file(f.root.join("Documents/a.md")).unwrap();
    assert_eq!(f.newest(&["~/Documents"], false, 8).0, ["Documents/sub/b.md"]);
}

#[test]
fn folders_with_nothing_indexed_are_named() {
    let f = fixture(&["Documents/a.md", "Documents2/b.md"]);
    let (files, empty) = f.newest(&["~/Documents", "~/Missing", "relative"], false, 8);
    assert_eq!(files, ["Documents/a.md"]);
    assert_eq!(empty, ["~/Missing", "relative"]);
}
