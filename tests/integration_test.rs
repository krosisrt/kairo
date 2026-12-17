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
    // `.ignore` applies outside a git repository too (`.gitignore` needs one).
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
