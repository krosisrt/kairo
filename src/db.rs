use anyhow::Result;
use rusqlite::Connection;
use std::path::Path;

/// Increment this whenever a schema change requires migration (e.g. tokenizer change).
const SCHEMA_VERSION: u32 = 9;

/// Open (or create) the SQLite database and initialise the schema.
pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;

    // Enable WAL mode for better concurrent read performance.
    conn.execute_batch("PRAGMA journal_mode=WAL;")?;
    conn.execute_batch("PRAGMA synchronous=NORMAL;")?;
    // Wait (rather than failing with SQLITE_BUSY) when another connection holds
    // the write lock — a background index job and a user file-op can now both
    // hold their own connection, and WAL serialises writers. Batched commits
    // keep any such wait down to a single batch.
    conn.execute_batch("PRAGMA busy_timeout=10000;")?; // 10 s
    // Fewer checkpoints while indexing (see `open_write`).
    conn.execute_batch("PRAGMA wal_autocheckpoint=8192;")?;
    // Increase cache size for faster queries.
    conn.execute_batch("PRAGMA cache_size=-32000;")?; // ~32 MB
    conn.execute_batch("PRAGMA temp_store=MEMORY;")?;

    migrate_schema(&conn)?;
    Ok(conn)
}

/// Open a writable connection for a background job.
///
/// Unlike [`open`], this does not run migrations — the schema is already
/// current by the time any job runs (the app migrates once at startup). The
/// point is that a long index/rebuild can hold *this* connection for its whole
/// duration without holding the shared `AppState` connection mutex, so the UI's
/// own writes (save, rename, delete) are never blocked behind a full scan; the
/// two connections serialise at the SQLite level, bounded by `busy_timeout`.
pub fn open_write(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode=WAL;")?;
    conn.execute_batch("PRAGMA synchronous=NORMAL;")?;
    // Copy the write-ahead log into the database every 32 MB rather than every
    // 4 MB: each copy ends in an fsync, and an index job writes hundreds of MB.
    // The job folds the log in (and truncates it) when it finishes.
    conn.execute_batch("PRAGMA wal_autocheckpoint=8192;")?;
    conn.execute_batch("PRAGMA busy_timeout=10000;")?;
    conn.execute_batch("PRAGMA cache_size=-32000;")?;
    conn.execute_batch("PRAGMA temp_store=MEMORY;")?;
    Ok(conn)
}

/// Open an existing database in read-only mode.
/// WAL mode is a file-level property so concurrent reads work without extra setup.
/// Use this for search queries to avoid blocking the write connection.
pub fn open_readonly(path: &Path) -> Result<Connection> {
    use rusqlite::OpenFlags;
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    // Tune read-side performance.
    conn.execute_batch("PRAGMA cache_size=-32000;")?;
    conn.execute_batch("PRAGMA temp_store=MEMORY;")?;
    conn.execute_batch("PRAGMA busy_timeout=10000;")?;
    Ok(conn)
}

fn migrate_schema(conn: &Connection) -> Result<()> {
    // Create the meta table first so we can always read/write the version.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_meta (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );",
    )?;

    let stored_version: u32 = conn
        .query_row(
            "SELECT value FROM schema_meta WHERE key = 'schema_version'",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    if stored_version < SCHEMA_VERSION {
        apply_migrations(conn, stored_version)?;
        conn.execute(
            "INSERT OR REPLACE INTO schema_meta (key, value) VALUES ('schema_version', ?1)",
            [SCHEMA_VERSION.to_string()],
        )?;
    }

    Ok(())
}

fn apply_migrations(conn: &Connection, from_version: u32) -> Result<()> {
    if from_version < 1 {
        // v0 → v1: create base tables.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS files (
                id          INTEGER PRIMARY KEY AUTOINCREMENT,
                path        TEXT    NOT NULL UNIQUE,
                mtime       INTEGER NOT NULL,
                size        INTEGER NOT NULL,
                indexed_at  INTEGER NOT NULL,
                file_kind   TEXT    NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_files_path ON files(path);
            CREATE TABLE IF NOT EXISTS indexed_folders (
                id   INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE
            );",
        )?;
    }

    if from_version < 2 {
        // v1 → v2: switch FTS5 tokenizer from porter to unicode61.
        // FTS5 virtual tables cannot be altered in place — drop and recreate.
        // File metadata in `files` is preserved; FTS content will be re-built
        // on the next `oculus reindex`.
        conn.execute_batch("DROP TABLE IF EXISTS file_index;")?;
        conn.execute_batch(
            "CREATE VIRTUAL TABLE file_index USING fts5(
                path   UNINDEXED,
                content,
                tokenize = 'unicode61 remove_diacritics 1'
            );",
        )?;
        // Mark all previously indexed files as needing a re-index by zeroing mtime.
        // This forces the incremental check to re-ingest them on the next run.
        conn.execute_batch("UPDATE files SET mtime = 0;")?;
        say_err!(
            "Note: FTS index upgraded (tokenizer changed). \
             Run `oculus reindex` to restore full-text search."
        );
    }

    if from_version < 3 {
        // v2 → v3: user-defined folder ordering. Existing rows keep their
        // current alphabetical order by seeding sort_order from `path`, so the
        // sidebar looks identical until someone actually drags something.
        conn.execute_batch(
            "ALTER TABLE indexed_folders ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;",
        )?;
        conn.execute_batch(
            "UPDATE indexed_folders SET sort_order = (
                 SELECT COUNT(*) FROM indexed_folders AS f2 WHERE f2.path < indexed_folders.path
             );",
        )?;
    }

    if from_version < 4 {
        // v3 → v4: key FTS rows by `rowid = files.id` instead of an UNINDEXED
        // `path` column. Deleting by path scanned the whole FTS table for every
        // file written, so indexing k files into an index of N cost O(k·N);
        // by rowid it is a b-tree lookup. Also adds prefix indexes for the
        // short `term*` queries search sends, and drops idx_files_path, which
        // duplicated the index SQLite already keeps for UNIQUE(path).
        //
        // The content is copied across rather than re-read from disk; v9 then
        // gives it its current form.
        conn.execute_batch(&format!(
            "BEGIN;
             CREATE VIRTUAL TABLE file_index_v4 USING fts5(content, tokenize = 'unicode61 remove_diacritics 1');
             INSERT INTO file_index_v4 (rowid, content)
                 SELECT f.id, fi.content FROM file_index fi JOIN files f ON f.path = fi.path
                 ORDER BY f.id;
             DROP TABLE file_index;
             ALTER TABLE file_index_v4 RENAME TO file_index;
             DROP INDEX IF EXISTS idx_files_path;
             COMMIT;"
        ))?;
    }

    if from_version < 5 {
        // v4 → v5: a trigram index for substring search ("erial.tools" finds
        // "serial.tools", which word-based FTS can't). It only narrows down
        // the candidate files — search then checks each one against its text in
        // file_index — so it stores no copy of the text (contentless) and no
        // positions (detail=none): about a third of the size of a full one.
        //
        // Created empty: filling it from file_index takes seconds on a large
        // index, so the GUI's indexing worker does that in the background (see
        // `indexer::build_substring_index`); search scans until it's ready.
        conn.execute_batch(&format!(
            "CREATE VIRTUAL TABLE IF NOT EXISTS file_trigram USING fts5({TRIGRAM_COLUMNS});"
        ))?;
        // A new database has nothing to fill in: it's complete from the start.
        let empty: bool = conn.query_row("SELECT NOT EXISTS (SELECT 1 FROM file_index)", [], |r| r.get(0))?;
        set_substring_index_ready(conn, empty)?;
    }

    if from_version < 6 {
        // v5 → v6: code symbols (definitions) from tree-sitter, for go to
        // definition and workspace symbols (see `symbols`). Filled in the
        // background from the stored text, as v5's substring index was.
        conn.execute_batch(SYMBOLS_TABLE_SQL)?;
        let empty: bool = conn.query_row("SELECT NOT EXISTS (SELECT 1 FROM file_index)", [], |r| r.get(0))?;
        set_flag(conn, SYMBOLS_READY_KEY, empty)?;
    }

    // (v6 → v7 dropped the word index's 3-character prefixes: v9 rebuilds it anyway.)

    if from_version < 8 {
        // v7 → v8: gentler merging of the full-text indexes' segments.
        tune_fts(conn)?;
    }

    if from_version < 9 {
        // v8 → v9: the files' text moves out of the word index into its own
        // table, compressed (see `text`), and the word index keeps only which
        // files a word is in, not where: nothing asked it for more, and the
        // positions were most of its size. An empty index is simply replaced;
        // a full one is converted in the background, from its own text (see
        // `indexer::rebuild_word_index`), search reading the old form meanwhile.
        conn.execute_batch(crate::text::TABLE_SQL)?;
        let empty: bool = conn.query_row("SELECT NOT EXISTS (SELECT 1 FROM file_index)", [], |r| r.get(0))?;
        if empty {
            conn.execute_batch(&format!(
                "DROP TABLE file_index; CREATE VIRTUAL TABLE file_index USING fts5({WORD_INDEX_COLUMNS});"
            ))?;
            tune_fts(conn)?;
        }
        set_flag(conn, WORD_INDEX_READY_KEY, empty)?;
    }

    Ok(())
}

/// Give back the space of pages left free — by a dropped table (the word
/// index's rebuild), a removed folder — once there is enough of it: at
/// least `min_free_bytes`, and a fifth of the file. SQLite reuses free pages
/// but never shrinks the file on its own. Returns whether it vacuumed.
pub fn reclaim_free_space(conn: &Connection, min_free_bytes: u64) -> Result<bool> {
    let page_size: u64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0))?;
    let pages: u64 = conn.query_row("PRAGMA page_count", [], |r| r.get(0))?;
    let free: u64 = conn.query_row("PRAGMA freelist_count", [], |r| r.get(0))?;
    if free * page_size < min_free_bytes || free * 5 < pages {
        return Ok(false);
    }
    conn.execute_batch("VACUUM;")?;
    Ok(true)
}

/// FTS5 settings for both full-text tables (stored in each table; re-applied
/// whenever one is created anew). `automerge` 8 rather than 4 lets more
/// segments pile up before they're merged: indexing about 10% faster, search
/// no slower (measured on 10,000 files, 2026-10-22).
pub fn tune_fts(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "INSERT INTO file_index(file_index, rank) VALUES('automerge', 8);
         INSERT INTO file_trigram(file_trigram, rank) VALUES('automerge', 8);",
    )?;
    Ok(())
}

/// Column spec of the word index (schema v9): which files a word is in, with no
/// positions and no text of its own (see `text`). Prefix queries are only sent
/// for terms of one or two characters.
pub const WORD_INDEX_COLUMNS: &str = "content, tokenize = 'unicode61 remove_diacritics 1', prefix = '2', \
     detail = 'none', content = '', contentless_delete = 1";

/// schema_meta key: '1' once the word index and the text have their v9 form.
pub const WORD_INDEX_READY_KEY: &str = "word_index_v9";

pub fn word_index_ready(conn: &Connection) -> bool {
    flag(conn, WORD_INDEX_READY_KEY)
}

pub fn set_word_index_ready(conn: &Connection, ready: bool) -> Result<()> {
    set_flag(conn, WORD_INDEX_READY_KEY, ready)
}

/// The definitions index. `name` compares ignoring (ASCII) case, so one index
/// serves exact lookups (re-checked with BINARY) and prefix ranges alike.
pub const SYMBOLS_TABLE_SQL: &str = "
    CREATE TABLE IF NOT EXISTS symbols (
        file_id   INTEGER NOT NULL,
        name      TEXT NOT NULL COLLATE NOCASE,
        kind      TEXT NOT NULL,
        line      INTEGER NOT NULL,
        col       INTEGER NOT NULL,
        end_line  INTEGER NOT NULL,
        container TEXT
    );
    CREATE INDEX IF NOT EXISTS idx_symbols_name ON symbols(name);
    CREATE INDEX IF NOT EXISTS idx_symbols_file ON symbols(file_id);";

/// schema_meta key: '1' once the definitions index covers every file.
pub const SYMBOLS_READY_KEY: &str = "symbols_ready";

/// A '1'/'0' flag in schema_meta; unset reads as false.
pub fn flag(conn: &Connection, key: &str) -> bool {
    conn.query_row("SELECT value FROM schema_meta WHERE key = ?1", [key], |r| r.get::<_, String>(0))
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub fn set_flag(conn: &Connection, key: &str, on: bool) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO schema_meta (key, value) VALUES (?1, ?2)",
        [key, if on { "1" } else { "0" }],
    )?;
    Ok(())
}

/// Column spec of the substring (trigram) index.
pub const TRIGRAM_COLUMNS: &str =
    "content, tokenize = 'trigram', detail = 'none', content = '', contentless_delete = 1";

/// schema_meta key: '1' once the substring index covers every file.
pub const TRIGRAM_READY_KEY: &str = "trigram_ready";

/// Whether the substring index is complete (search can rely on it).
pub fn substring_index_ready(conn: &Connection) -> bool {
    flag(conn, TRIGRAM_READY_KEY)
}

pub fn set_substring_index_ready(conn: &Connection, ready: bool) -> Result<()> {
    set_flag(conn, TRIGRAM_READY_KEY, ready)
}

/// Whether the definitions index is complete.
pub fn symbol_index_ready(conn: &Connection) -> bool {
    flag(conn, SYMBOLS_READY_KEY)
}

pub fn set_symbol_index_ready(conn: &Connection, ready: bool) -> Result<()> {
    set_flag(conn, SYMBOLS_READY_KEY, ready)
}
