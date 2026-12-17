//! Resolving the paths in stack traces and compiler messages.

use std::io::Write;
use std::path::{Path, PathBuf};

use oculus::config::IndexConfig;
use oculus::{db, indexer, locate};
use tempfile::TempDir;

fn write(path: &Path, content: &str) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::File::create(path).unwrap().write_all(content.as_bytes()).unwrap();
    path.to_path_buf()
}

fn setup() -> (TempDir, PathBuf, tempfile::NamedTempFile, rusqlite::Connection) {
    let dir = TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(&root.join("app/src/main.py"), "x");
    write(&root.join("app/src/util.py"), "x");
    write(&root.join("lib/src/util.py"), "x");
    write(&root.join("java/com/acme/Foo.java"), "x");
    write(&root.join("logs/run.log"), "x");
    let db_file = tempfile::NamedTempFile::new().unwrap();
    let mut conn = db::open(db_file.path()).unwrap();
    let cfg = IndexConfig {
        allowed_extensions: ["py", "java", "log"].iter().map(|s| s.to_string()).collect(),
        ..IndexConfig::default()
    };
    indexer::index_folder(&mut conn, &root, &cfg).unwrap();
    (dir, root, db_file, conn)
}

fn names(found: &[String], root: &Path) -> Vec<String> {
    found.iter().map(|p| p.strip_prefix(&format!("{}/", root.display())).unwrap_or(p).to_string()).collect()
}

#[test]
fn an_existing_absolute_path_is_taken_as_it_is() {
    let (_d, root, _f, conn) = setup();
    let hint = root.join("app/src/main.py").to_string_lossy().to_string();
    assert_eq!(names(&locate::resolve_hint(&conn, &hint, None).unwrap(), &root), vec!["app/src/main.py"]);
    let quoted = format!("file://{hint}");
    assert_eq!(locate::resolve_hint(&conn, &quoted, None).unwrap().len(), 1);
}

#[test]
fn a_path_from_another_machine_finds_its_tail_in_the_index() {
    let (_d, root, _f, conn) = setup();
    let found = locate::resolve_hint(&conn, "/home/ci/build/app/src/main.py", None).unwrap();
    assert_eq!(names(&found, &root), vec!["app/src/main.py"]);
}

#[test]
fn a_relative_path_is_tried_above_the_file_it_was_in() {
    let (_d, root, _f, conn) = setup();
    let from = root.join("logs/run.log").to_string_lossy().to_string();
    let found = locate::resolve_hint(&conn, "./app/src/util.py", Some(&from)).unwrap();
    assert_eq!(names(&found, &root), vec!["app/src/util.py"]);
}

#[test]
fn an_ambiguous_name_lists_the_nearest_first() {
    let (_d, root, _f, conn) = setup();
    // A file beside the one it was found in wins outright.
    let from = root.join("lib/src/other.py").to_string_lossy().to_string();
    let found = locate::resolve_hint(&conn, "util.py", Some(&from)).unwrap();
    assert_eq!(names(&found, &root), vec!["lib/src/util.py"]);
    // Otherwise every match, those sharing more of its path first.
    let from = root.join("lib/other/x.py").to_string_lossy().to_string();
    let found = locate::resolve_hint(&conn, "util.py", Some(&from)).unwrap();
    assert_eq!(names(&found, &root), vec!["lib/src/util.py", "app/src/util.py"]);
    // A longer tail narrows it down.
    let found = locate::resolve_hint(&conn, "nowhere/app/src/util.py", None).unwrap();
    assert_eq!(names(&found, &root), vec!["app/src/util.py"]);
}

#[test]
fn java_package_paths_and_unknown_files() {
    let (_d, root, _f, conn) = setup();
    assert_eq!(names(&locate::resolve_hint(&conn, "com/acme/Foo.java", None).unwrap(), &root), vec!["java/com/acme/Foo.java"]);
    assert!(locate::resolve_hint(&conn, "missing.py", None).unwrap().is_empty());
    assert!(locate::resolve_hint(&conn, "", None).unwrap().is_empty());
}
