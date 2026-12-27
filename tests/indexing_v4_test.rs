//! Schema v4 (FTS keyed by rowid), path-level updates, and streaming search.

use std::io::Write;
use std::path::{Path, PathBuf};

use oculus::{config::IndexConfig, db, indexer, search};
use tempfile::TempDir;

fn test_db() -> (tempfile::NamedTempFile, rusqlite::Connection) {
    let f = tempfile::NamedTempFile::new().unwrap();
    let conn = db::open(f.path()).unwrap();
    (f, conn)
}

fn write(path: &Path, content: &str) -> PathBuf {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::File::create(path).unwrap().write_all(content.as_bytes()).unwrap();
    path.to_path_buf()
}

fn indexed_paths(conn: &rusqlite::Connection) -> Vec<String> {
    let mut stmt = conn.prepare("SELECT path FROM files ORDER BY path").unwrap();
    stmt.query_map([], |r| r.get(0)).unwrap().filter_map(|r| r.ok()).collect()
}

fn hits(conn: &rusqlite::Connection, q: &str) -> Vec<String> {
    let mut paths: Vec<String> = search::search(conn, q, &IndexConfig::default())
        .unwrap()
        .into_iter()
        .filter(|r| !matches!(r.source, search::ResultSource::Path))
        .map(|r| r.path)
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

/// A canonical temp dir, so paths match what the indexer stores.
fn root() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().canonicalize().unwrap();
    (dir, path)
}

#[test]
fn migrates_a_v3_database_without_losing_text() {
    let f = tempfile::NamedTempFile::new().unwrap();
    {
        // A database as v0.9.12 left it.
        let c = rusqlite::Connection::open(f.path()).unwrap();
        c.execute_batch(
            "CREATE TABLE schema_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO schema_meta VALUES ('schema_version', '3');
             CREATE TABLE files (id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE,
                 mtime INTEGER NOT NULL, size INTEGER NOT NULL, indexed_at INTEGER NOT NULL, file_kind TEXT NOT NULL);
             CREATE INDEX idx_files_path ON files(path);
             CREATE TABLE indexed_folders (id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE,
                 sort_order INTEGER NOT NULL DEFAULT 0);
             CREATE VIRTUAL TABLE file_index USING fts5(path UNINDEXED, content,
                 tokenize = 'unicode61 remove_diacritics 1');
             INSERT INTO files (path, mtime, size, indexed_at, file_kind) VALUES ('/n/a.md', 1, 5, 1, 'note');
             INSERT INTO files (path, mtime, size, indexed_at, file_kind) VALUES ('/n/b.md', 1, 5, 1, 'note');
             INSERT INTO file_index (path, content) VALUES ('/n/a.md', 'alpha quasar');
             INSERT INTO file_index (path, content) VALUES ('/n/b.md', 'beta nebula');",
        )
        .unwrap();
    }
    let conn = db::open(f.path()).unwrap();
    let version: String = conn
        .query_row("SELECT value FROM schema_meta WHERE key = 'schema_version'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, "9");
    // The definitions index starts empty too, for the same reason.
    assert!(!db::symbol_index_ready(&conn));
    // The substring index starts empty after the upgrade: search still works,
    // by checking every file, until it has been built.
    assert!(!db::substring_index_ready(&conn));
    assert_eq!(hits(&conn, "quasar"), vec!["/n/a.md"]);
    assert_eq!(hits(&conn, "uasa"), vec!["/n/a.md"]);
    let mut conn = conn;
    indexer::build_substring_index(&mut conn, &mut |_, _| {}).unwrap();
    assert!(db::substring_index_ready(&conn));
    assert_eq!(hits(&conn, "uasa"), vec!["/n/a.md"]);
    assert_eq!(hits(&conn, "nebula"), vec!["/n/b.md"]);
    let dup: Option<String> = conn
        .query_row("SELECT name FROM sqlite_master WHERE name = 'idx_files_path'", [], |r| r.get(0))
        .ok();
    assert!(dup.is_none(), "the duplicate path index is dropped");

    // The text then moves out of the word index, compressed.
    assert!(!db::word_index_ready(&conn));
    indexer::rebuild_word_index(&mut conn, &mut |_, _| {}).unwrap();
    assert!(db::word_index_ready(&conn));
    assert_eq!(oculus::text::get(&conn, 1).unwrap().as_deref(), Some("alpha quasar"));
    let sql: String = conn.query_row("SELECT sql FROM sqlite_master WHERE name = 'file_index'", [], |r| r.get(0)).unwrap();
    assert!(sql.contains("prefix = '2'") && sql.contains("detail = 'none'"), "{sql}");
    assert_eq!(hits(&conn, "ne"), vec!["/n/b.md"]);
}

#[test]
fn a_v6_word_index_is_rebuilt_in_its_current_form() {
    let f = tempfile::NamedTempFile::new().unwrap();
    {
        // A v6 database: the word index still has its 3-character prefixes.
        let conn = db::open(f.path()).unwrap();
        conn.execute_batch(
            "DROP TABLE file_index;
             CREATE VIRTUAL TABLE file_index USING fts5(content, tokenize = 'unicode61 remove_diacritics 1', prefix = '2 3');
             INSERT INTO files (path, mtime, size, indexed_at, file_kind) VALUES ('/n/a.md', 1, 5, 1, 'note');
             INSERT INTO file_index (rowid, content) SELECT id, 'alpha quasar' FROM files;
             INSERT INTO file_trigram (rowid, content) SELECT id, 'alpha quasar' FROM files;
             UPDATE schema_meta SET value = '6' WHERE key = 'schema_version';
             DELETE FROM schema_meta WHERE key = 'word_index_v9';",
        )
        .unwrap();
    }
    let mut conn = db::open(f.path()).unwrap();
    // Search works before the rebuild, and after.
    assert!(!db::word_index_ready(&conn));
    assert_eq!(hits(&conn, "quasar"), vec!["/n/a.md"]);
    indexer::rebuild_word_index(&mut conn, &mut |_, _| {}).unwrap();
    assert!(db::word_index_ready(&conn));
    let sql: String = conn.query_row("SELECT sql FROM sqlite_master WHERE name = 'file_index'", [], |r| r.get(0)).unwrap();
    assert!(sql.contains("prefix = '2'") && sql.contains("detail = 'none'"), "{sql}");
    let automerge: i64 = conn.query_row("SELECT v FROM file_index_config WHERE k = 'automerge'", [], |r| r.get(0)).unwrap();
    assert_eq!(automerge, 8, "the rebuilt table keeps the tuning");
    assert_eq!(hits(&conn, "quasar"), vec!["/n/a.md"]);
    assert_eq!(hits(&conn, "al"), vec!["/n/a.md"]);
}

/// Writing to a database not converted yet (the command line, say) converts it
/// first; an interrupted conversion starts over.
#[test]
fn a_v8_database_is_converted_before_it_is_written_to() {
    let (_d, dir) = root();
    let f = tempfile::NamedTempFile::new().unwrap();
    {
        let conn = db::open(f.path()).unwrap();
        conn.execute_batch(
            "DROP TABLE file_index;
             CREATE VIRTUAL TABLE file_index USING fts5(content, tokenize = 'unicode61 remove_diacritics 1', prefix = '2');
             INSERT INTO files (path, mtime, size, indexed_at, file_kind) VALUES ('/n/a.md', 1, 5, 1, 'note');
             INSERT INTO file_index (rowid, content) SELECT id, 'alpha quasar' FROM files;
             INSERT INTO file_trigram (rowid, content) SELECT id, 'alpha quasar' FROM files;
             DROP TABLE file_text;
             UPDATE schema_meta SET value = '8' WHERE key = 'schema_version';
             DELETE FROM schema_meta WHERE key = 'word_index_v9';",
        )
        .unwrap();
    }
    let mut conn = db::open(f.path()).unwrap();
    assert_eq!(hits(&conn, "quasar"), vec!["/n/a.md"], "read from its old place");
    // As an interrupted conversion leaves it.
    conn.execute_batch(
        "CREATE VIRTUAL TABLE file_index_v9 USING fts5(content);
         INSERT INTO file_text SELECT id, 3, x'00' FROM files;",
    )
    .unwrap();
    let new = write(&dir.join("b.md"), "beta nebula");
    indexer::index_folder(&mut conn, &dir, &IndexConfig::default()).unwrap();
    assert!(db::word_index_ready(&conn));
    assert_eq!(hits(&conn, "quasar"), vec!["/n/a.md"]);
    assert_eq!(hits(&conn, "nebula"), vec![new.to_string_lossy().to_string()]);
}

/// More files than one chunk, matches in order of date, and none lost.
#[test]
fn a_search_over_many_files_finds_them_all() {
    let (_d, dir) = root();
    for i in 0..700 {
        write(&dir.join(format!("n{i}.md")), &format!("note {i} {}", if i % 7 == 0 { "walrus_x" } else { "seal" }));
    }
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &IndexConfig::default()).unwrap();
    assert_eq!(hits(&conn, "walrus_x").len(), 100);
    let opts = search::SearchOptions { regex: true, ..Default::default() };
    let found = search::search_with(&conn, r"walrus_\w", &opts, &IndexConfig::default(), &|| false).unwrap().results;
    assert_eq!(found.len(), 100);
}

#[test]
fn a_new_database_has_the_current_word_index_at_once() {
    let (_f, conn) = test_db();
    assert!(db::word_index_ready(&conn));
    let sql: String = conn.query_row("SELECT sql FROM sqlite_master WHERE name = 'file_index'", [], |r| r.get(0)).unwrap();
    assert!(sql.contains("prefix = '2'") && sql.contains("detail = 'none'"), "{sql}");
}

#[test]
fn reindexing_replaces_text_instead_of_duplicating_it() {
    let (_d, dir) = root();
    let file = write(&dir.join("a.md"), "first version mentions walrus");
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &IndexConfig::default()).unwrap();
    // A different size, so the change is seen whatever the mtime resolution.
    write(&file, "second version mentions narwhal instead");
    indexer::index_folder(&mut conn, &dir, &IndexConfig::default()).unwrap();

    assert!(hits(&conn, "walrus").is_empty());
    assert_eq!(hits(&conn, "narwhal").len(), 1);
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM file_index", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1);
}

#[test]
fn a_file_growing_past_the_log_threshold_loses_its_indexed_text() {
    let (_d, dir) = root();
    let file = write(&dir.join("app.log"), "small log with marmot\n");
    let cfg = IndexConfig { log_threshold_bytes: 1024, ..IndexConfig::default() };
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();
    assert_eq!(hits(&conn, "marmot").len(), 1);

    write(&file, &"line without the word\n".repeat(200));
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM file_index", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 0, "a large log is searched by streaming, not from stale text");
}

#[test]
fn folders_sharing_a_name_prefix_stay_separate() {
    let (_d, base) = root();
    let notes = base.join("notes");
    let archive = base.join("notes-archive");
    write(&notes.join("a.md"), "in notes");
    write(&archive.join("b.md"), "in the archive");
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &notes, &IndexConfig::default()).unwrap();
    indexer::index_folder(&mut conn, &archive, &IndexConfig::default()).unwrap();

    // Re-scanning notes must not purge the archive (it used to: LIKE 'notes%').
    indexer::index_folder(&mut conn, &notes, &IndexConfig::default()).unwrap();
    assert_eq!(indexed_paths(&conn).len(), 2);

    indexer::remove_under(&mut conn, &notes.to_string_lossy()).unwrap();
    let left = indexed_paths(&conn);
    assert_eq!(left.len(), 1);
    assert!(left[0].ends_with("notes-archive/b.md"));
}

#[test]
fn index_paths_adds_updates_and_removes_files() {
    let (_d, dir) = root();
    let a = write(&dir.join("a.md"), "apple");
    let (_db, mut conn) = test_db();
    let roots = vec![dir.clone()];
    let cfg = IndexConfig::default();
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();

    let b = write(&dir.join("sub/b.md"), "banana");
    let changes = indexer::index_paths(&mut conn, &roots, std::slice::from_ref(&b), &cfg).unwrap();
    assert_eq!(changes.upserted.len(), 1);
    assert_eq!(hits(&conn, "banana").len(), 1);

    write(&a, "apple and cherry");
    let changes = indexer::index_paths(&mut conn, &roots, std::slice::from_ref(&a), &cfg).unwrap();
    assert_eq!(changes.upserted.len(), 1);
    assert_eq!(hits(&conn, "cherry").len(), 1);

    std::fs::remove_file(&a).unwrap();
    let changes = indexer::index_paths(&mut conn, &roots, std::slice::from_ref(&a), &cfg).unwrap();
    assert_eq!(changes.removed, vec![a.to_string_lossy().to_string()]);
    assert!(hits(&conn, "apple").is_empty());

    // Paths outside every indexed folder are ignored.
    let (_o, outside) = root();
    let stray = write(&outside.join("x.md"), "stray");
    let changes = indexer::index_paths(&mut conn, &roots, &[stray], &cfg).unwrap();
    assert!(changes.is_empty());
}

#[test]
fn index_paths_follows_a_folder_rename() {
    let (_d, dir) = root();
    write(&dir.join("old/one.md"), "one");
    write(&dir.join("old/deep/two.md"), "two");
    let (_db, mut conn) = test_db();
    let cfg = IndexConfig::default();
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();

    std::fs::rename(dir.join("old"), dir.join("new")).unwrap();
    let changes =
        indexer::index_paths(&mut conn, std::slice::from_ref(&dir), &[dir.join("old"), dir.join("new")], &cfg).unwrap();
    assert_eq!(changes.removed.len(), 2);
    assert_eq!(changes.upserted.len(), 2);
    let paths = indexed_paths(&conn);
    assert!(paths.iter().all(|p| p.contains("/new/")), "{paths:?}");
}

#[test]
fn index_paths_applies_the_ignore_rules_of_folders_above() {
    let (_d, dir) = root();
    // (.ignore files count; .gitignore does not.)
    write(&dir.join(".ignore"), "generated/\n");
    let (_db, mut conn) = test_db();
    let cfg = IndexConfig::default();
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();

    // A file deep inside an ignored folder, a hidden folder, and an ignored
    // build directory: a full scan skips all three, so must a path update.
    let ignored = write(&dir.join("generated/sub/out.md"), "should not be indexed");
    let hidden = write(&dir.join(".cache/notes.md"), "should not be indexed");
    let build = write(&dir.join("target/doc.md"), "should not be indexed");
    let kept = write(&dir.join("kept/fine.md"), "indexed");
    let changes = indexer::index_paths(&mut conn, std::slice::from_ref(&dir), &[ignored, hidden, build, kept], &cfg).unwrap();
    assert_eq!(changes.upserted.len(), 1, "{:?}", changes.upserted);
    assert!(changes.upserted[0].path.ends_with("kept/fine.md"));

    // And a full scan agrees.
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();
    let paths = indexed_paths(&conn);
    assert_eq!(paths.len(), 1, "{paths:?}");
}

fn big_log(dir: &Path, name: &str, lines: &[&str]) -> PathBuf {
    let mut body = String::new();
    for _ in 0..400 {
        body.push_str("2026-10-20 INFO nothing to see here\n");
    }
    for l in lines {
        body.push_str(l);
        body.push('\n');
    }
    write(&dir.join(name), &body)
}

#[test]
fn streaming_search_is_case_insensitive_and_needs_every_term_on_one_line() {
    let (_d, dir) = root();
    big_log(&dir, "service.log", &[
        "2026-10-20 ERROR Échec de connexion à la base",
        "2026-10-20 error timeout on worker 7",
        "2026-10-20 WARN timeout alone",
    ]);
    let cfg = IndexConfig { log_threshold_bytes: 1024, ..IndexConfig::default() };
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();

    let found = |q: &str| -> Vec<String> {
        search::search(&conn, q, &cfg)
            .unwrap()
            .into_iter()
            .filter(|r| matches!(r.source, search::ResultSource::Stream))
            .map(|r| r.snippet)
            .collect()
    };
    let both = found("ERROR timeout");
    assert_eq!(both.len(), 1, "{both:?}");
    assert!(both[0].contains("worker 7"));
    // Non-ASCII terms match regardless of case too.
    assert_eq!(found("échec").len(), 1);
    assert_eq!(found("timeout").len(), 2);
}

#[test]
fn a_large_file_that_is_no_log_is_searched_too() {
    let (_d, dir) = root();
    for name in ["dump.txt", "export.csv", "notes.md", "data.json"] {
        big_log(&dir, name, &["the needle is here"]);
    }
    let cfg = IndexConfig { log_threshold_bytes: 1024, ..IndexConfig::default() };
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();

    let mut found: Vec<String> = search::search(&conn, "needle", &cfg)
        .unwrap()
        .into_iter()
        .filter(|r| matches!(r.source, search::ResultSource::Stream))
        .map(|r| r.path.rsplit('/').next().unwrap().to_owned())
        .collect();
    found.sort();
    assert_eq!(found, ["data.json", "dump.txt", "export.csv", "notes.md"]);
}

#[test]
fn streaming_search_reads_the_current_size_of_a_rotated_log() {
    let (_d, dir) = root();
    let log = big_log(&dir, "rotating.log", &["2026-10-20 ERROR before rotation"]);
    let cfg = IndexConfig { log_threshold_bytes: 1024, ..IndexConfig::default() };
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();

    // Rotated: now much smaller than the size the index recorded.
    write(&log, "2026-10-20 ERROR after rotation\n");
    let results = search::search(&conn, "rotation", &cfg).unwrap();
    assert!(
        results.iter().any(|r| r.snippet.contains("after rotation")),
        "{:?}",
        results.iter().map(|r| &r.snippet).collect::<Vec<_>>()
    );
}

#[test]
fn search_survives_a_query_with_nothing_searchable() {
    let (_d, dir) = root();
    write(&dir.join("a.md"), "content");
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &IndexConfig::default()).unwrap();
    assert!(search::search(&conn, "!!!", &IndexConfig::default()).is_ok());
}

#[test]
fn name_search_treats_percent_and_underscore_literally() {
    let (_d, dir) = root();
    write(&dir.join("my_notes.md"), "a");
    write(&dir.join("myxnotes.md"), "b");
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &IndexConfig::default()).unwrap();
    let names: Vec<String> = search::search(&conn, "my_notes", &IndexConfig::default())
        .unwrap()
        .into_iter()
        .filter(|r| matches!(r.source, search::ResultSource::Path))
        .map(|r| r.path)
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].ends_with("my_notes.md"));
}

#[test]
fn space_freed_by_a_removed_folder_is_given_back() {
    let (_d, dir) = root();
    for i in 0..60 {
        // Words that don't repeat: repeated text is stored in next to nothing.
        let text: String = (0..1500u64).map(|w| format!("{:x} ", (w + i * 1500 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))).collect();
        write(&dir.join(format!("big/f{i}.md")), &text);
    }
    write(&dir.join("keep.md"), "kept");
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &IndexConfig::default()).unwrap();
    let pages = |c: &rusqlite::Connection| c.query_row("PRAGMA page_count", [], |r| r.get::<_, i64>(0)).unwrap();
    let before = pages(&conn);
    indexer::remove_under(&mut conn, &dir.join("big").to_string_lossy()).unwrap();
    // Too little to bother with by default…
    assert!(!db::reclaim_free_space(&conn, 64 * 1024 * 1024).unwrap());
    // …but given back when asked.
    assert!(db::reclaim_free_space(&conn, 0).unwrap());
    assert!(pages(&conn) < before / 2, "{} pages, from {before}", pages(&conn));
    assert_eq!(hits(&conn, "kept"), vec![dir.join("keep.md").to_string_lossy().to_string()]);
}
