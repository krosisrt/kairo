//! Indexing: walk folders, detect changed files by (mtime, size), and keep the
//! `files` table and the FTS index in step.
//!
//! FTS rows are keyed by `rowid = files.id` (schema v4), so replacing or
//! dropping one file's text is a b-tree lookup, not a scan of the whole index.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use ignore::WalkBuilder;
use rayon::prelude::*;
use rusqlite::Connection;
use serde::Serialize;

use crate::config::IndexConfig;
use crate::exclude::Excludes;
use crate::file_utils::{self, FileKind};

/// SQL condition: `path` is `?1` itself or anything below it. `'0'` is the
/// character after `'/'`, so the range is exactly `?1/…` — unlike
/// `LIKE ?1 || '%'`, which also matched siblings sharing the prefix
/// (`/x/notes` took `/x/notes-archive` with it) and treated `_`/`%` as wildcards.
pub const UNDER_PATH: &str = "(path = ?1 OR (path >= ?1 || '/' AND path < ?1 || '0'))";

/// Batch size for index writes: large enough that per-transaction overhead
/// stays negligible, small enough that the write lock is never held long
/// enough for a UI query to feel it — and the most file content held in
/// memory at once.
const WRITE_BATCH: usize = 500;

/// A file as stored in the index, reported to callers that patch a file list
/// instead of reloading it.
#[derive(Debug, Clone, Serialize)]
pub struct FileRow {
    pub path: String,
    pub file_kind: String,
    pub size: i64,
    pub mtime: i64,
}

/// What an `index_paths` pass changed.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Changes {
    /// Added or modified files.
    pub upserted: Vec<FileRow>,
    /// Paths whose rows were removed.
    pub removed: Vec<String>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.upserted.is_empty() && self.removed.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

/// Index a single folder (incremental — only changed/new files are processed).
pub fn index_folder(conn: &mut Connection, folder: &Path, cfg: &IndexConfig) -> Result<()> {
    index_folder_with_progress(conn, folder, cfg, &mut |_, _| {}).map(|_| ())
}

/// As `index_folder`, but reports `(done, total)` after each committed batch
/// so a GUI can show progress instead of appearing frozen. Returns how many
/// files were written or removed (0: the index was already up to date).
pub fn index_folder_with_progress(
    conn: &mut Connection,
    folder: &Path,
    cfg: &IndexConfig,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<usize> {
    // Register the folder so `reindex` can find it later.
    conn.execute(
        "INSERT OR IGNORE INTO indexed_folders (path, sort_order) \
         VALUES (?1, (SELECT COALESCE(MAX(sort_order), -1) + 1 FROM indexed_folders))",
        [folder.to_string_lossy().as_ref()],
    )?;

    let known = load_known(conn, folder)?;
    let entries = walk(folder, folder, None, cfg, &Arc::new(Excludes::new(folder, &cfg.ignore_patterns)));
    say!("Found {} candidate files in {}", entries.len(), folder.display());

    let on_disk: HashSet<String> = entries.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let purged = purge_missing(conn, &known, |p| !on_disk.contains(p))?;
    if !purged.is_empty() {
        say!("Removed {} stale entries.", purged.len());
    }

    let pending = changed_files(&entries, &known);
    let written = ingest(conn, &pending, cfg, progress)?;
    say!("Indexing complete — {} files updated.", written.len());
    Ok(written.len() + purged.len())
}

/// Bring the index up to date for specific paths — what a file watcher
/// reports — instead of rescanning whole folders.
///
/// A path that is gone takes its rows (and, for a folder, every row under it)
/// with it; a folder is walked in full (one moved or copied in arrives as a
/// single event); a file is looked at together with its folder's other files.
/// The same ignore rules as a full scan apply (.ignore files, hidden files,
/// ignored directories, the user's patterns), including those of the folders
/// above it. Paths outside `roots` are ignored.
pub fn index_paths(
    conn: &mut Connection,
    roots: &[PathBuf],
    paths: &[PathBuf],
    cfg: &IndexConfig,
) -> Result<Changes> {
    let mut changes = Changes::default();
    // (root, target, depth below target)
    let mut targets: Vec<(PathBuf, PathBuf, Option<usize>)> = Vec::new();

    let unique: HashSet<&PathBuf> = paths.iter().collect();
    for path in unique {
        // The innermost indexed folder holding it.
        let Some(root) = roots.iter().filter(|r| path.starts_with(r)).max_by_key(|r| r.as_os_str().len()) else {
            continue;
        };
        match std::fs::symlink_metadata(path) {
            Err(_) => changes.removed.extend(remove_under(conn, &path.to_string_lossy())?),
            Ok(m) if m.is_dir() => targets.push((root.clone(), path.clone(), None)),
            // A database a program works on changes all the time, and only its size and date with
            // it: a listed one waits for the next scan.
            Ok(m) if m.is_file() && listed_database(conn, path)? => {}
            Ok(m) if m.is_file() => {
                if let Some(parent) = path.parent() {
                    targets.push((root.clone(), parent.to_path_buf(), Some(1)));
                }
            }
            Ok(_) => {} // symlinks and the like are never indexed
        }
    }

    // A full walk of a folder covers anything below it.
    let full: Vec<PathBuf> = targets.iter().filter(|t| t.2.is_none()).map(|t| t.1.clone()).collect();
    targets.retain(|(_, target, depth)| {
        !full.iter().any(|f| target.starts_with(f) && (target != f || depth.is_some()))
    });
    targets.sort_by(|a, b| a.1.cmp(&b.1));
    targets.dedup_by(|a, b| a.1 == b.1 && a.2 == b.2);

    let mut rules: HashMap<PathBuf, Arc<Excludes>> = HashMap::new();
    for (root, target, depth) in targets {
        let excludes =
            rules.entry(root.clone()).or_insert_with(|| Arc::new(Excludes::new(&root, &cfg.ignore_patterns)));
        if excluded_below(&root, &target, cfg, excludes) {
            continue;
        }
        let entries = walk(&root, &target, depth, cfg, excludes);
        let known = load_known(conn, &target)?;
        let on_disk: HashSet<String> = entries.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        // Rows in the walked area that the walk didn't find: deleted, or no
        // longer eligible (renamed to an excluded extension, newly ignored).
        let walked = |p: &str| match depth {
            None => true,
            Some(_) => Path::new(p).parent() == Some(target.as_path()),
        };
        changes.removed.extend(purge_missing(conn, &known, |p| walked(p) && !on_disk.contains(p))?);
        let pending = changed_files(&entries, &known);
        changes.upserted.extend(ingest(conn, &pending, cfg, &mut |_, _| {})?);
    }
    Ok(changes)
}

fn listed_database(conn: &Connection, path: &Path) -> Result<bool> {
    if !crate::database_file::has_name(path) {
        return Ok(false);
    }
    let mut stmt = conn.prepare_cached("SELECT 1 FROM files WHERE path = ?1 AND file_kind = 'database'")?;
    Ok(stmt.exists([path.to_string_lossy().as_ref()])?)
}

/// Remove `path` and everything below it from the index. Returns the paths removed.
pub fn remove_under(conn: &mut Connection, path: &str) -> Result<Vec<String>> {
    let rows: Vec<(i64, String)> = {
        let mut stmt = conn.prepare_cached(&format!("SELECT id, path FROM files WHERE {UNDER_PATH}"))?;
        let rows = stmt.query_map([path], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.filter_map(|r| r.ok()).collect()
    };
    delete_ids(conn, rows.iter().map(|r| r.0))?;
    Ok(rows.into_iter().map(|r| r.1).collect())
}

/// Re-scan all previously indexed folders (incremental).
pub fn reindex(conn: &mut Connection, cfg: &IndexConfig) -> Result<usize> {
    reindex_with_progress(conn, cfg, &mut |_, _| {})
}

/// As `reindex`, but forwards each folder's `(done, total)` to `progress` so
/// a GUI rebuild can show a bar instead of freezing. Returns how many files
/// were written or removed across all folders.
pub fn reindex_with_progress(
    conn: &mut Connection,
    cfg: &IndexConfig,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<usize> {
    let folders: Vec<String> = {
        let mut stmt = conn.prepare("SELECT path FROM indexed_folders")?;
        let result: Vec<String> = stmt
            .query_map([], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        result
    };

    if folders.is_empty() {
        say!("No indexed folders found. Use `oculus index <folder>` first.");
        return Ok(0);
    }

    let mut changed = 0;
    for folder in folders {
        let path = PathBuf::from(&folder);
        if path.exists() {
            say!("Re-indexing: {}", folder);
            changed += index_folder_with_progress(conn, &path, cfg, progress)?;
        } else {
            say!("Skipping {} (folder no longer exists)", folder);
        }
    }
    Ok(changed)
}

// ---------------------------------------------------------------------------
// Walking
// ---------------------------------------------------------------------------

/// Eligible files at or below `target`, which lies inside the indexed folder
/// `root`, down to `depth` levels below `target` (all of them when None).
///
/// The walk always starts at `root` and only descends along the way to
/// `target`, so rules that apply above `target` still apply: a folder ignored
/// by `root/.ignore`, a hidden folder (unless hidden files are shown), a
/// built-in ignored directory or a user pattern excludes everything inside it,
/// exactly as in a full scan.
/// Respects .ignore files via the `ignore` crate; .gitignore has no say.
///
/// With hidden files shown, the `.env` files of every folder walked come too,
/// even where `.ignore` lists them: they are what
/// people want to see. A `.env` inside an ignored folder stays out.
fn walk(root: &Path, target: &Path, depth: Option<usize>, cfg: &IndexConfig, excludes: &Arc<Excludes>) -> Vec<PathBuf> {
    let mut builder = WalkBuilder::new(root);
    builder
        .hidden(!cfg.show_hidden) // skip hidden files/dirs unless asked for
        // Git's rules say what to commit, not what to look at: a script's output
        // is often ignored, and would never show (owner, 2026-12-22).
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(true)       // respect .ignore files
        .follow_links(false);
    let target_depth = target.strip_prefix(root).map(|r| r.components().count()).unwrap_or(0);
    if let Some(d) = depth {
        builder.max_depth(Some(target_depth + d));
    }

    // Prune at traversal time: filter_entry stops the walker descending into a
    // rejected directory, so its whole subtree is skipped.
    let target_owned = target.to_path_buf();
    let root_owned = root.to_path_buf();
    let rules = Arc::clone(excludes);
    builder.filter_entry(move |e| {
        let name = e.file_name().to_string_lossy();
        if file_utils::is_ignored_dir(&name) {
            return false;
        }
        // Only the way down to the target, and what's inside it.
        let p = e.path();
        if !p.starts_with(&target_owned) && !target_owned.starts_with(p) {
            return false;
        }
        let is_dir = e.file_type().is_some_and(|t| t.is_dir());
        !p.strip_prefix(&root_owned).is_ok_and(|rel| rules.matches(p, rel, is_dir))
    });

    let mut files = Vec::new();
    let mut dirs = Vec::new();
    for e in builder.build().filter_map(|e| e.ok()) {
        let Some(t) = e.file_type() else { continue };
        if !e.path().starts_with(target) {
            continue;
        }
        if t.is_file() {
            if file_utils::is_eligible(e.path(), cfg) {
                files.push(e.into_path());
            }
        } else if t.is_dir() && cfg.show_hidden {
            // Its files lie one level deeper: within reach of `depth`?
            let below = e.depth().saturating_sub(target_depth);
            if depth.is_none_or(|d| below < d) {
                dirs.push(e.into_path());
            }
        }
    }

    if cfg.show_hidden {
        let found: HashSet<PathBuf> = files.iter().cloned().collect();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                if !file_utils::is_env_name(&name.to_string_lossy())
                    || !entry.file_type().is_ok_and(|t| t.is_file())
                    || found.contains(&path)
                    || path.strip_prefix(root).is_ok_and(|rel| excludes.matches(&path, rel, false))
                {
                    continue;
                }
                files.push(path);
            }
        }
    }
    files
}

/// A cheap pre-check for watcher paths: inside a built-in ignored directory
/// below `root`, one the user excludes, or a hidden one while hidden files aren't shown, nothing is
/// ever indexed — skip the walk.
fn excluded_below(root: &Path, path: &Path, cfg: &IndexConfig, excludes: &Excludes) -> bool {
    let Ok(rel) = path.strip_prefix(root) else { return true };
    rel.components().any(|c| {
        let name = c.as_os_str().to_string_lossy();
        (!cfg.show_hidden && file_utils::is_hidden_name(&name)) || file_utils::is_ignored_dir(&name)
    }) || excludes.covers_file(root, path)
}

// ---------------------------------------------------------------------------
// Change detection and writing
// ---------------------------------------------------------------------------

/// Indexed files at or below a path: path → (id, mtime, size, kind).
type Known = HashMap<String, (i64, u64, u64, String)>;

fn load_known(conn: &Connection, under: &Path) -> Result<Known> {
    let mut stmt = conn.prepare_cached(&format!("SELECT path, id, mtime, size, file_kind FROM files WHERE {UNDER_PATH}"))?;
    let rows = stmt.query_map([under.to_string_lossy().as_ref()], |row| {
        Ok((row.get::<_, String>(0)?, (row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

/// A file whose (mtime, size) differs from the index, or that is new; or one that an older Kairo
/// took for another kind: the text of a file with secrets must go.
struct Pending {
    path: PathBuf,
    mtime: u64,
    size: u64,
}

fn mtime_secs(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Stat every entry in parallel and keep the new or changed ones. Metadata only:
/// no content is read until `ingest`, chunk by chunk.
fn changed_files(entries: &[PathBuf], known: &Known) -> Vec<Pending> {
    entries
        .par_iter()
        .filter_map(|path| {
            let meta = std::fs::metadata(path).ok()?;
            let (mtime, size) = (mtime_secs(&meta), meta.len());
            if let Some((_, db_mtime, db_size, kind)) = known.get(path.to_string_lossy().as_ref()) {
                if *db_mtime == mtime && *db_size == size && *kind == file_utils::classify(path).as_str() {
                    return None;
                }
            }
            Some(Pending { path: path.clone(), mtime, size })
        })
        .collect()
}

/// Data collected about a file that needs to be written to the DB.
struct IngestedFile {
    path: PathBuf,
    mtime: u64,
    size: u64,
    kind: FileKind,
    /// None means the file is a large log — store metadata only, skip FTS.
    content: Option<String>,
    /// The same, compressed for storing (see `text`).
    packed: Option<Vec<u8>>,
    /// Its definitions, for a code file (see `symbols`).
    symbols: Vec<crate::symbols::Symbol>,
}

fn read_file(p: &Pending, cfg: &IndexConfig) -> Option<IngestedFile> {
    // A SQLite file is listed by its name: its first bytes only are read, never its content. A
    // `.db` of another program is as any binary file: left out.
    if crate::database_file::has_name(&p.path) {
        return crate::database_file::is_database(&p.path).then(|| IngestedFile {
            path: p.path.clone(),
            mtime: p.mtime,
            size: p.size,
            kind: FileKind::Database,
            content: None,
            packed: None,
            symbols: Vec::new(),
        });
    }
    let workbook = crate::workbook::is_workbook(&p.path);
    if !workbook && file_utils::is_binary(&p.path) {
        return None;
    }
    let kind = file_utils::classify(&p.path);
    // Large logs: store metadata only; they are searched by streaming instead.
    // Secrets: their name only, never their text.
    // Excel files: their cells' text, bounded by itself rather than by the file's size. One that
    // can't be read (a password, damage) is listed by its name.
    let content = if workbook {
        crate::workbook::index_text(&p.path, crate::workbook::MAX_INDEX_BYTES)
            .map_err(|e| crate::say_err!("{}: {e}", p.path.display()))
            .ok()
    } else if p.size > cfg.log_threshold_bytes || kind == file_utils::FileKind::Secret {
        None
    } else {
        std::fs::read(&p.path).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    };
    // Parsed and packed here, on the reading threads, rather than while writing.
    let packed = content.as_deref().and_then(|text| crate::text::pack(text).ok());
    // (A text that can't be stored can't be checked for a match either.)
    let content = content.filter(|_| packed.is_some());
    let symbols = content
        .as_deref()
        .map(|text| crate::symbols::index_symbols(&p.path.to_string_lossy(), text))
        .unwrap_or_default();
    Some(IngestedFile {
        path: p.path.clone(),
        mtime: p.mtime,
        size: p.size,
        kind,
        content,
        packed,
        symbols,
    })
}

/// Read and write `pending` a chunk at a time — reading (and parsing) a chunk
/// in parallel, writing it in one transaction, then dropping it — so memory
/// stays bounded however large the folder. The next chunk is read while one is
/// written: the database takes one writer, and on code the parsing kept it
/// waiting. At most two chunks are held at once. Reports `(done, total)`.
fn ingest(
    conn: &mut Connection,
    pending: &[Pending],
    cfg: &IndexConfig,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<FileRow>> {
    let total = pending.len();
    if total == 0 {
        progress(0, 0);
        return Ok(Vec::new());
    }
    // A database from before schema v9 is converted before it is written to.
    if !crate::db::word_index_ready(conn) {
        rebuild_word_index(conn, &mut |_, _| {})?;
    }
    let mut written = Vec::new();
    let mut done = 0usize;
    std::thread::scope(|scope| -> Result<()> {
        // Rendezvous: a read chunk waits until the writer takes it.
        let (tx, rx) = std::sync::mpsc::sync_channel::<(usize, Vec<IngestedFile>)>(0);
        scope.spawn(move || {
            for chunk in pending.chunks(WRITE_BATCH) {
                let files: Vec<IngestedFile> = chunk.par_iter().filter_map(|p| read_file(p, cfg)).collect();
                // The writer has stopped (an error): stop reading.
                if tx.send((chunk.len(), files)).is_err() {
                    break;
                }
            }
        });
        for (n, files) in rx {
            written.extend(write_batch(conn, files)?);
            done += n;
            progress(done, total);
        }
        Ok(())
    })?;
    Ok(written)
}

/// Write files to the database in a single transaction.
///
/// In three passes, for FTS5's sake: it flushes its pending writes to a new
/// segment whenever a write's rowid isn't above the previous one's, so
/// replacing each file's text in turn (delete rowid n, insert rowid n) flushed
/// on every file — thousands of tiny segments, merged over and over. Instead:
/// the rows; then the old text of the files that had some, all deleted first;
/// then the new text, in rowid order. A first index deletes nothing at all.
fn write_batch(conn: &mut Connection, files: Vec<IngestedFile>) -> Result<Vec<FileRow>> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let tx = conn.transaction()?;
    let mut rows = Vec::with_capacity(files.len());
    {
        let mut existing = tx.prepare_cached("SELECT id FROM files WHERE path = ?1")?;
        // An upsert keeps the row (and its id, the FTS rowid) where
        // INSERT OR REPLACE deleted and re-inserted it.
        let mut upsert = tx.prepare_cached(
            "INSERT INTO files (path, mtime, size, indexed_at, file_kind) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(path) DO UPDATE SET
                 mtime = excluded.mtime, size = excluded.size,
                 indexed_at = excluded.indexed_at, file_kind = excluded.file_kind
             RETURNING id",
        )?;

        // 1. The rows, noting which files were indexed before.
        let mut written: Vec<(i64, bool, IngestedFile)> = Vec::with_capacity(files.len());
        for f in files {
            let path = f.path.to_string_lossy().into_owned();
            let had_row = existing.query_row([&path], |r| r.get::<_, i64>(0)).is_ok();
            let id: i64 = upsert.query_row(
                rusqlite::params![path, f.mtime, f.size, now, f.kind.as_str()],
                |r| r.get(0),
            )?;
            rows.push(FileRow {
                path,
                file_kind: f.kind.as_str().to_string(),
                size: f.size as i64,
                mtime: f.mtime as i64,
            });
            written.push((id, had_row, f));
        }
        written.sort_by_key(|w| w.0);

        // 2. Their old text out — including a file that grew past the log
        //    threshold, which has none any more and must not stay searchable.
        let mut drop_text = tx.prepare_cached("DELETE FROM file_index WHERE rowid = ?1")?;
        let mut drop_grams = tx.prepare_cached("DELETE FROM file_trigram WHERE rowid = ?1")?;
        for (id, had_row, _) in &written {
            if *had_row {
                drop_text.execute([id])?;
                drop_grams.execute([id])?;
                crate::text::remove(&tx, *id)?;
            }
        }

        // 3. The new text and symbols, in rowid order.
        let mut add_text = tx.prepare_cached("INSERT INTO file_index (rowid, content) VALUES (?1, ?2)")?;
        let mut add_grams = tx.prepare_cached("INSERT INTO file_trigram (rowid, content) VALUES (?1, ?2)")?;
        for (id, _, f) in &written {
            if let (Some(text), Some(packed)) = (&f.content, &f.packed) {
                crate::text::put(&tx, *id, text.len(), packed)?;
                add_text.execute(rusqlite::params![id, text])?;
                add_grams.execute(rusqlite::params![id, text])?;
            }
            crate::symbols::store(&tx, *id, &f.symbols)?;
        }
    }
    tx.commit()?;
    Ok(rows)
}

/// Give the word index and the files' text their schema-v9 form (see `db` and
/// `text`): the text is packed into `file_text` and indexed anew into a second
/// table, a batch at a time in rowid order, and the two are swapped at the end,
/// so search goes on meanwhile. Started over from scratch if it was
/// interrupted. Reports `(done, total)`.
pub fn rebuild_word_index(conn: &mut Connection, progress: &mut dyn FnMut(usize, usize)) -> Result<()> {
    let total: usize = conn.query_row("SELECT COUNT(*) FROM file_index", [], |r| r.get::<_, i64>(0))? as usize;
    conn.execute_batch(&format!(
        "DROP TABLE IF EXISTS file_index_v9; CREATE VIRTUAL TABLE file_index_v9 USING fts5({});
         DELETE FROM file_text;",
        crate::db::WORD_INDEX_COLUMNS
    ))?;
    let mut last: i64 = 0;
    let mut done = 0usize;
    loop {
        let tx = conn.transaction()?;
        let batch: Vec<(i64, String)> = {
            let mut stmt =
                tx.prepare_cached("SELECT rowid, content FROM file_index WHERE rowid > ?1 ORDER BY rowid LIMIT ?2")?;
            let rows = stmt.query_map(rusqlite::params![last, WRITE_BATCH as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let Some(&(upto, _)) = batch.last() else {
            tx.commit()?;
            break;
        };
        let packed: Vec<Vec<u8>> =
            batch.par_iter().map(|(_, text)| crate::text::pack(text)).collect::<Result<_>>()?;
        {
            let mut add = tx.prepare_cached("INSERT INTO file_index_v9 (rowid, content) VALUES (?1, ?2)")?;
            for ((id, text), data) in batch.iter().zip(&packed) {
                crate::text::put(&tx, *id, text.len(), data)?;
                add.execute(rusqlite::params![id, text])?;
            }
        }
        tx.commit()?;
        last = upto;
        done += batch.len();
        progress(done.min(total), total);
    }
    let tx = conn.transaction()?;
    tx.execute_batch("DROP TABLE file_index; ALTER TABLE file_index_v9 RENAME TO file_index;")?;
    crate::db::tune_fts(&tx)?;
    crate::db::set_word_index_ready(&tx, true)?;
    tx.commit()?;
    Ok(())
}

/// Fill the substring (trigram) index from the text already in the word
/// index, a batch at a time, then mark it ready. For databases migrated to
/// schema v5, whose substring index starts empty. Reports `(done, total)`.
pub fn build_substring_index(conn: &mut Connection, progress: &mut dyn FnMut(usize, usize)) -> Result<()> {
    let total: usize = conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get::<_, i64>(0))? as usize;
    let mut last: i64 = 0;
    let mut done = 0usize;
    loop {
        let tx = conn.transaction()?;
        let ids: Vec<i64> = {
            let mut stmt = tx.prepare_cached("SELECT id FROM files WHERE id > ?1 ORDER BY id LIMIT ?2")?;
            let rows = stmt.query_map(rusqlite::params![last, WRITE_BATCH as i64], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let Some(&page_end) = ids.last() else {
            tx.commit()?;
            break;
        };
        let mut batch: Vec<(i64, String)> = Vec::with_capacity(ids.len());
        for id in &ids {
            if let Some(text) = crate::text::get(&tx, *id)? {
                batch.push((*id, text));
            }
        }
        {
            // Delete first: a row written since the build began is already in.
            let mut drop_grams = tx.prepare_cached("DELETE FROM file_trigram WHERE rowid = ?1")?;
            let mut add_grams = tx.prepare_cached("INSERT INTO file_trigram (rowid, content) VALUES (?1, ?2)")?;
            for (id, text) in &batch {
                drop_grams.execute([id])?;
                add_grams.execute(rusqlite::params![id, text])?;
            }
        }
        tx.commit()?;
        last = page_end;
        done += ids.len();
        progress(done.min(total), total);
    }
    crate::db::set_substring_index_ready(conn, true)?;
    Ok(())
}

/// Fill the definitions index from the text already stored, for the code
/// files among those indexed, then mark it ready. For databases migrated to
/// schema v6, whose definitions index starts empty. Reports `(done, total)`.
pub fn build_symbol_index(conn: &mut Connection, progress: &mut dyn FnMut(usize, usize)) -> Result<()> {
    let total: usize = conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get::<_, i64>(0))? as usize;
    let mut last: i64 = 0;
    let mut done = 0usize;
    loop {
        // Ids and paths first: only code files' text is worth loading.
        let page: Vec<(i64, String)> = {
            let mut stmt = conn.prepare_cached("SELECT id, path FROM files WHERE id > ?1 ORDER BY id LIMIT ?2")?;
            let rows = stmt.query_map(rusqlite::params![last, WRITE_BATCH as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.filter_map(|r| r.ok()).collect()
        };
        let Some(&(page_end, _)) = page.last() else { break };
        let texts: Vec<(i64, String, String)> = {
            page.iter()
                .filter(|(_, path)| crate::symbols::Lang::from_path(path).is_some())
                .filter_map(|(id, path)| {
                    let text = crate::text::get(conn, *id).ok()??;
                    Some((*id, path.clone(), text))
                })
                .collect()
        };
        let parsed: Vec<(i64, Vec<crate::symbols::Symbol>)> = texts
            .par_iter()
            .map(|(id, path, text)| (*id, crate::symbols::index_symbols(path, text)))
            .collect();
        let tx = conn.transaction()?;
        for (id, symbols) in &parsed {
            crate::symbols::store(&tx, *id, symbols)?;
        }
        tx.commit()?;
        last = page_end;
        done += page.len();
        progress(done.min(total), total);
    }
    crate::db::set_symbol_index_ready(conn, true)?;
    Ok(())
}

/// Delete the known rows for which `gone(path)` holds. Returns their paths.
fn purge_missing(conn: &mut Connection, known: &Known, gone: impl Fn(&str) -> bool) -> Result<Vec<String>> {
    let stale: Vec<(&String, i64)> = known.iter().filter(|(p, _)| gone(p)).map(|(p, v)| (p, v.0)).collect();
    delete_ids(conn, stale.iter().map(|s| s.1))?;
    Ok(stale.into_iter().map(|s| s.0.clone()).collect())
}

fn delete_ids(conn: &mut Connection, ids: impl Iterator<Item = i64>) -> Result<()> {
    // In rowid order: FTS5 flushes its pending writes whenever a rowid doesn't
    // increase (see `write_batch`).
    let mut ids: Vec<i64> = ids.collect();
    ids.sort_unstable();
    let tx = conn.transaction()?;
    {
        let mut drop_text = tx.prepare_cached("DELETE FROM file_index WHERE rowid = ?1")?;
        let mut drop_grams = tx.prepare_cached("DELETE FROM file_trigram WHERE rowid = ?1")?;
        let mut drop_symbols = tx.prepare_cached("DELETE FROM symbols WHERE file_id = ?1")?;
        let mut drop_row = tx.prepare_cached("DELETE FROM files WHERE id = ?1")?;
        for id in ids {
            drop_text.execute([id])?;
            drop_grams.execute([id])?;
            crate::text::remove(&tx, id)?;
            drop_symbols.execute([id])?;
            drop_row.execute([id])?;
        }
    }
    tx.commit()?;
    Ok(())
}
