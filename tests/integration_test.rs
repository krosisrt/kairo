//! Integration tests: write files to a temp dir, index, search, assert results.

use std::io::Write;
use std::path::Path;

use oculus::{config::IndexConfig, db, indexer, search};
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Create an in-memory (temp file) SQLite DB, initialised with the app schema.
fn test_db() -> (tempfile::NamedTempFile, rusqlite::Connection) {
    let f = tempfile::NamedTempFile::new().unwrap();
    let conn = db::open(f.path()).unwrap();
    (f, conn)
}

/// Write `content` to `dir/filename` and return the full path.
fn write_file(dir: &Path, filename: &str, content: &str) -> std::path::PathBuf {
    let path = dir.join(filename);
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(content.as_bytes()).unwrap();
    path
}

fn default_cfg() -> IndexConfig {
    IndexConfig::default()
}

// ---------------------------------------------------------------------------
// Indexing tests
// ---------------------------------------------------------------------------

#[test]
fn index_creates_fts_entries() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "notes.md", "The quick brown fox jumps over the lazy dog");
    write_file(dir.path(), "server.log", "Error: connection timeout on port 5432");

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    let count: u64 = conn
        .query_row("SELECT COUNT(*) FROM file_index", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2, "Both text files should have FTS entries");

    let file_count: u64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .unwrap();
    assert_eq!(file_count, 2);
}

#[test]
fn index_is_incremental() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "a.md", "First content");
    write_file(dir.path(), "b.md", "Second content");

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    // Re-run without changing any file — should process 0 files.
    let result = indexer::index_folder(&mut conn, dir.path(), &default_cfg());
    assert!(result.is_ok());

    // Only 2 entries should still exist.
    let count: u64 = conn
        .query_row("SELECT COUNT(*) FROM file_index", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
}

#[test]
fn index_skips_binary_files() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "text.md", "Normal markdown content");

    // Write a binary file with a .txt extension (should be skipped once binary check runs).
    {
        let path = dir.path().join("binary.log");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(b"\x00\x01\x02binary\x00data").unwrap();
    }

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    let count: u64 = conn
        .query_row("SELECT COUNT(*) FROM file_index", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1, "Binary file should be skipped");
}

#[test]
fn stale_files_purged_after_deletion() {
    let dir = TempDir::new().unwrap();
    let path_a = write_file(dir.path(), "a.md", "Keep this file");
    let path_b = write_file(dir.path(), "b.md", "Delete this file");

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    // Confirm both indexed.
    let count: u64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);

    // Delete b.md from disk, then re-index.
    std::fs::remove_file(&path_b).unwrap();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    let count_after: u64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count_after, 1, "Deleted file should be purged from DB");

    let fts_count: u64 = conn
        .query_row("SELECT COUNT(*) FROM file_index", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fts_count, 1, "Deleted file should be purged from FTS index");

    // Suppress unused variable warning.
    let _ = path_a;
}

#[test]
fn large_log_metadata_only() {
    let dir = TempDir::new().unwrap();

    // Write a large log file above a tiny threshold.
    {
        let path = dir.path().join("big.log");
        let mut f = std::fs::File::create(&path).unwrap();
        // Write 2 MB of text to exceed our test threshold.
        let line = "2026-01-01 ERROR: something went wrong in the service\n";
        for _ in 0..(2 * 1024 * 1024 / line.len() + 1) {
            f.write_all(line.as_bytes()).unwrap();
        }
    }

    let cfg = IndexConfig {
        log_threshold_bytes: 1024 * 1024, // 1 MB threshold
        ..IndexConfig::default()
    };

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &cfg).unwrap();

    // File should appear in `files` (metadata stored).
    let file_count: u64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .unwrap();
    assert_eq!(file_count, 1, "Large log should have a metadata row");

    // But should NOT appear in FTS index (too large).
    let fts_count: u64 = conn
        .query_row("SELECT COUNT(*) FROM file_index", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fts_count, 0, "Large log should not be in the FTS index");
}

// ---------------------------------------------------------------------------
// Search tests
// ---------------------------------------------------------------------------

#[test]
fn fts_search_finds_content() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "alpha.md", "The database timeout caused repeated failures");
    write_file(dir.path(), "beta.md", "All systems normal, no issues detected");

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    let results = search::search(&conn, "database timeout", &default_cfg()).unwrap();
    assert_eq!(results.len(), 1, "Only alpha.md should match");
    assert!(results[0].path.ends_with("alpha.md"));
}

#[test]
fn fts_search_no_results() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "notes.md", "Completely unrelated content here");

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    let results = search::search(&conn, "unicorn rainbow", &default_cfg()).unwrap();
    assert!(results.is_empty());
}

#[test]
fn fts_search_prefix_matching() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "log.md", "Authentication failure detected at login");

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    // "auth" should match "Authentication" via prefix query.
    let results = search::search(&conn, "auth", &default_cfg()).unwrap();
    assert!(!results.is_empty(), "Prefix query should match");
}

#[test]
fn search_returns_snippet() {
    let dir = TempDir::new().unwrap();
    write_file(
        dir.path(),
        "events.md",
        "Many lines of content.\nCritical error: disk full.\nOther content here.",
    );

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    let results = search::search(&conn, "critical error", &default_cfg()).unwrap();
    assert!(!results.is_empty());
    assert!(
        !results[0].snippet.is_empty(),
        "Snippet should not be empty"
    );
}

#[test]
fn index_prunes_ignored_directories() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "keep.md", "indexed content");

    // Files that live inside built-in ignore dirs must never be indexed, even
    // when their extension is allowed. Regression guard: these used to be walked
    // because the dir filter ran on files, not on traversal.
    std::fs::create_dir_all(dir.path().join("node_modules")).unwrap();
    write_file(&dir.path().join("node_modules"), "dep.md", "dependency noise");
    std::fs::create_dir_all(dir.path().join("target/debug")).unwrap();
    write_file(&dir.path().join("target/debug"), "artifact.md", "build output");
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    write_file(&dir.path().join(".git"), "config.md", "vcs metadata");

    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();

    let paths: Vec<String> = {
        let mut stmt = conn.prepare("SELECT path FROM files ORDER BY path").unwrap();
        stmt.query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
    };

    assert_eq!(paths.len(), 1, "only keep.md should be indexed, got: {paths:?}");
    assert!(paths[0].ends_with("keep.md"));
}

// ---------------------------------------------------------------------------
// Hidden files
// ---------------------------------------------------------------------------

/// Indexed paths below `root`, relative to it, sorted.
fn indexed(conn: &rusqlite::Connection, root: &Path) -> Vec<String> {
    let mut stmt = conn.prepare("SELECT path FROM files ORDER BY path").unwrap();
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
    let prefix = format!("{}/", root.display());
    rows.map(|r| r.unwrap().trim_start_matches(&prefix).to_string()).collect()
}

fn hidden_tree() -> TempDir {
    let dir = TempDir::new().unwrap();
    let d = dir.path();
    std::fs::create_dir_all(d.join(".github/workflows")).unwrap();
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::create_dir_all(d.join("secret-stuff")).unwrap();
    write_file(d, "notes.md", "plain");
    write_file(d, ".gitignore", "target/");
    write_file(d, ".env", "API_TOKEN=hunter2secret");
    write_file(d, ".env.example", "API_TOKEN=changeme");
    write_file(d, ".github/workflows/ci.yml", "on: push");
    write_file(&d.join("app"), ".env.local", "DB_PASSWORD=swordfish");
    write_file(&d.join("secret-stuff"), ".env", "IGNORED=1");
    // `.ignore` applies everywhere; `.gitignore` nowhere.
    write_file(d, ".ignore", ".env*\n!.env.example\nsecret-stuff/\n");
    dir
}

#[test]
fn hidden_files_are_left_out_by_default() {
    let dir = hidden_tree();
    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();
    assert_eq!(indexed(&conn, dir.path()), vec!["notes.md"]);
}

#[test]
fn shown_hidden_files_include_ignored_env_files_but_not_their_text() {
    let dir = hidden_tree();
    let cfg = IndexConfig { show_hidden: true, ..IndexConfig::default() };
    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &cfg).unwrap();
    assert_eq!(
        indexed(&conn, dir.path()),
        vec![".env", ".env.example", ".github/workflows/ci.yml", ".gitignore", ".ignore", "app/.env.local", "notes.md"],
        "a .env inside an ignored folder stays out"
    );

    let kind = |name: &str| -> String {
        conn.query_row(
            "SELECT file_kind FROM files WHERE path = ?1",
            [dir.path().join(name).to_string_lossy()],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(kind(".env"), "secret");
    assert_eq!(kind("app/.env.local"), "secret");
    assert_eq!(kind(".env.example"), "config");

    // The secrets' text is never stored, so no search finds it.
    for word in ["hunter2secret", "swordfish"] {
        let hits: u64 = conn
            .query_row("SELECT COUNT(*) FROM file_index WHERE file_index MATCH ?1", [word], |r| r.get(0))
            .unwrap();
        assert_eq!(hits, 0, "{word} must not be in the index");
    }

    // Hiding them again drops them on the next scan.
    indexer::index_folder(&mut conn, dir.path(), &default_cfg()).unwrap();
    assert_eq!(indexed(&conn, dir.path()), vec!["notes.md"]);
}

#[test]
fn the_text_of_an_env_file_with_a_name_is_not_kept_and_goes_if_it_was() {
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "prod.env", "API_TOKEN=hunter2secret");
    let mut cfg = default_cfg();
    cfg.allowed_extensions.push("env".into());
    let (_db_file, mut conn) = test_db();
    let hits = |conn: &rusqlite::Connection| -> u64 { conn.query_row("SELECT COUNT(*) FROM file_index WHERE file_index MATCH 'hunter2secret'", [], |r| r.get(0)).unwrap() };
    indexer::index_folder(&mut conn, dir.path(), &cfg).unwrap();
    assert_eq!(indexed(&conn, dir.path()), vec!["prod.env"]);
    assert_eq!(hits(&conn), 0);

    // As an older Kairo left it: a note, with its text. The next scan takes the text out, though the file is the same.
    let id: i64 = conn.query_row("SELECT id FROM files", [], |r| r.get(0)).unwrap();
    conn.execute("UPDATE files SET file_kind = 'note'", []).unwrap();
    conn.execute("INSERT INTO file_index (rowid, content) VALUES (?1, 'API_TOKEN=hunter2secret')", [id]).unwrap();
    assert_eq!(hits(&conn), 1);
    indexer::index_folder(&mut conn, dir.path(), &cfg).unwrap();
    assert_eq!(hits(&conn), 0);
    let kind: String = conn.query_row("SELECT file_kind FROM files", [], |r| r.get(0)).unwrap();
    assert_eq!(kind, "secret");
}

#[test]
fn a_watcher_change_to_an_ignored_env_file_is_picked_up() {
    let dir = hidden_tree();
    let cfg = IndexConfig { show_hidden: true, ..IndexConfig::default() };
    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, dir.path(), &cfg).unwrap();
    let new_env = write_file(&dir.path().join("app"), ".env.test", "X=1");
    let roots = vec![dir.path().to_path_buf()];
    let changes = indexer::index_paths(&mut conn, &roots, &[new_env.clone()], &cfg).unwrap();
    assert!(indexed(&conn, dir.path()).contains(&"app/.env.test".to_string()), "{:?}", changes.upserted.len());
    assert!(indexed(&conn, dir.path()).contains(&"app/.env.local".to_string()), "its sibling stays");
}

/// A script's output in a repository that ignores it is listed like any file;
/// the built-in skipped folders, `.ignore` and the user's patterns still apply.
#[test]
fn gitignore_does_not_hide_files() {
    let dir = TempDir::new().unwrap();
    let d = dir.path();
    for sub in [".git/info", "out", "target", "mine"] {
        std::fs::create_dir_all(d.join(sub)).unwrap();
    }
    write_file(d, ".gitignore", "*.conf\nout/\n");
    write_file(&d.join(".git/info"), "exclude", "local.md\n");
    write_file(d, ".ignore", "private.md\n");
    write_file(d, "notes.md", "plain");
    write_file(d, "local.md", "excluded from git");
    write_file(d, "private.md", "left out by .ignore");
    write_file(&d.join("out"), "report.md", "generated");
    write_file(&d.join("target"), "built.md", "build output");
    write_file(&d.join("mine"), "x.md", "left out by a pattern");
    let cfg = IndexConfig { ignore_patterns: vec!["mine".to_string()], ..IndexConfig::default() };
    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, d, &cfg).unwrap();
    assert_eq!(indexed(&conn, d), vec!["local.md", "notes.md", "out/report.md"]);

    // Created while the folder is watched.
    let conf = write_file(d, "peer.conf", "generated");
    indexer::index_paths(&mut conn, &[d.to_path_buf()], &[conf], &cfg).unwrap();
    assert_eq!(indexed(&conn, d), vec!["local.md", "notes.md", "out/report.md", "peer.conf"]);
}

/// An excluded folder goes at the next scan, stays out when it changes, and
/// comes back when the rule goes.
#[test]
fn excluded_paths_leave_the_index() {
    let dir = TempDir::new().unwrap();
    let d = dir.path();
    std::fs::create_dir_all(d.join(".next-e2e/x")).unwrap();
    std::fs::create_dir_all(d.join("logs/2025-03")).unwrap();
    write_file(d, "kept.md", "plain");
    let built = write_file(&d.join(".next-e2e/x"), "a.md", "built");
    let old = write_file(&d.join("logs/2025-03"), "b.md", "old");
    let all = IndexConfig { show_hidden: true, ..IndexConfig::default() };
    let some = IndexConfig {
        ignore_patterns: vec![".next-*".into(), r"re:^logs/2025-\d{2}$".into(), "re:(".into()],
        ..all.clone()
    };
    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, d, &all).unwrap();
    assert_eq!(indexed(&conn, d).len(), 3);
    indexer::index_folder(&mut conn, d, &some).unwrap();
    assert_eq!(indexed(&conn, d), vec!["kept.md"]);
    indexer::index_paths(&mut conn, &[d.to_path_buf()], &[built, old], &some).unwrap();
    assert_eq!(indexed(&conn, d), vec!["kept.md"]);
    indexer::index_folder(&mut conn, d, &all).unwrap();
    assert_eq!(indexed(&conn, d).len(), 3);
}

/// Printing to a closed pipe used to panic, which ended the GUI's indexing thread.
#[test]
fn indexing_survives_a_closed_stdout() {
    let data = TempDir::new().unwrap();
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "notes.md", "plain");
    let closed = || {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        writer
    };
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_oculus"))
        .arg("index")
        .arg(dir.path())
        .env("OCULUS_DATA_DIR", data.path())
        .env("HOME", data.path())
        .stdout(closed())
        .stderr(closed())
        .status()
        .unwrap();
    assert!(status.success(), "{status}");
    let conn = db::open(&data.path().join("index.db")).unwrap();
    let files: u64 = conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0)).unwrap();
    assert_eq!(files, 1);
}

/// An indexed folder missing at first (an unplugged drive) is watched once it is there.
#[test]
fn a_folder_that_appears_later_is_watched() {
    use std::time::Duration;
    let parent = TempDir::new().unwrap();
    let root = parent.path().canonicalize().unwrap().join("drive");
    let (tx, rx) = std::sync::mpsc::channel();
    let roots = vec![root.clone()];
    oculus::watcher::spawn(move || roots.clone(), IndexConfig::default, move |paths| {
        let _ = tx.send(paths);
    });
    let wait_for = |path: &Path| {
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < until {
            if rx.recv_timeout(Duration::from_millis(500)).is_ok_and(|ps| ps.iter().any(|p| p == path)) {
                return true;
            }
        }
        false
    };
    std::thread::sleep(Duration::from_millis(1500));
    std::fs::create_dir(&root).unwrap();
    assert!(wait_for(&root), "the folder is reported whole once it is back");
    let file = write_file(&root, "new.conf", "x");
    assert!(wait_for(&file), "and what is created in it afterwards");
}

/// What the watcher reports, and what the index holds once it has been told: files created,
/// renamed and deleted, a folder moved in and out, all in a root reached through a link.
#[cfg(unix)]
#[test]
fn changes_in_a_watched_folder_reach_the_index() {
    use std::time::{Duration, Instant};
    let parent = TempDir::new().unwrap();
    let base = parent.path().canonicalize().unwrap();
    let real = base.join("real");
    let outside = base.join("outside");
    std::fs::create_dir_all(outside.join("moved/deep")).unwrap();
    std::fs::create_dir(&real).unwrap();
    write_file(&outside.join("moved/deep"), "in.md", "came with its folder");
    write_file(&real, "first.md", "there from the start");
    let root = base.join("link");
    std::os::unix::fs::symlink(&real, &root).unwrap();

    let cfg = IndexConfig::default();
    let (_db_file, mut conn) = test_db();
    indexer::index_folder(&mut conn, &root, &cfg).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let roots = vec![root.clone()];
    let watched = roots.clone();
    oculus::watcher::spawn(move || watched.clone(), IndexConfig::default, move |paths| {
        let _ = tx.send(paths);
    });
    std::thread::sleep(Duration::from_millis(1500));

    let mut becomes = |what: &str, want: &[&str]| {
        let until = Instant::now() + Duration::from_secs(20);
        let mut seen = Vec::new();
        while Instant::now() < until {
            if let Ok(paths) = rx.recv_timeout(Duration::from_millis(500)) {
                indexer::index_paths(&mut conn, &roots, &paths, &cfg).unwrap();
                seen.extend(paths);
            }
            if indexed(&conn, &root) == want {
                return;
            }
        }
        panic!("{what}: the index holds {:?}, reported: {seen:?}", indexed(&conn, &root));
    };

    write_file(&real, "new.md", "x");
    becomes("a file created", &["first.md", "new.md"]);
    std::fs::rename(real.join("new.md"), real.join("other.md")).unwrap();
    becomes("a file renamed", &["first.md", "other.md"]);
    std::fs::rename(outside.join("moved"), real.join("moved")).unwrap();
    becomes("a folder moved in", &["first.md", "moved/deep/in.md", "other.md"]);
    write_file(&real.join("moved/deep"), "later.md", "x");
    becomes("a file in the folder moved in", &["first.md", "moved/deep/in.md", "moved/deep/later.md", "other.md"]);
    std::fs::rename(real.join("moved"), outside.join("back")).unwrap();
    becomes("a folder moved out", &["first.md", "other.md"]);
    std::fs::remove_file(real.join("other.md")).unwrap();
    becomes("a file deleted", &["first.md"]);
}
