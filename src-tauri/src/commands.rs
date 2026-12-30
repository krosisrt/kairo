use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use oculus::{config, db, file_utils, find, locate, search, symbols, usage, AppConfig};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::disk;
use crate::indexing::{IndexWorker, Job};
use crate::labels;
use crate::paths::PathPolicy;

// ---------------------------------------------------------------------------
// Shared application state
// ---------------------------------------------------------------------------

pub struct AppState {
    pub conn: Mutex<rusqlite::Connection>,
    pub app_cfg: Mutex<AppConfig>,
    /// Which paths the webviews may read, write, rename and delete.
    pub policy: PathPolicy,
}

impl AppState {
    /// Changes a setting, in config.toml as it is now and so here (see `AppConfig::change`).
    fn change_config(&self, f: impl FnOnce(&mut AppConfig)) -> Result<ConfigDto, String> {
        let mut cfg = self.app_cfg.lock().unwrap();
        *cfg = AppConfig::change(|c| {
            f(c);
            Ok(())
        })
        .map_err(|e| e.to_string())?;
        Ok(ConfigDto::from_cfg(&cfg))
    }
}

/// Write the policy's grant lists back to `config.toml` if they changed.
fn persist_grants(state: &AppState) {
    let granted = state.policy.granted_paths();
    let read_granted = state.policy.read_granted_paths();
    let same = {
        let cfg = state.app_cfg.lock().unwrap();
        cfg.granted_paths == granted && cfg.read_granted_paths == read_granted
    };
    if !same {
        let saved = state.change_config(|cfg| {
            cfg.granted_paths = granted;
            cfg.read_granted_paths = read_granted;
        });
        if let Err(e) = saved {
            oculus::say_err!("could not save granted paths: {e}");
        }
    }
}

/// Grant the webviews access to a path the user chose, and remember it.
pub fn grant_path(state: &AppState, path: &Path) {
    if state.policy.grant(path) {
        persist_grants(state);
    }
}

/// Grant the webviews a file another app handed Kairo, for reading only, and remember it.
pub fn grant_read(state: &AppState, path: &Path) {
    if state.policy.grant_read(path) {
        persist_grants(state);
    }
}

/// Progress payload for the `index_progress` event.
#[derive(serde::Serialize, Clone)]
pub struct IndexProgress {
    /// Folder being scanned, so the UI can name it.
    pub folder: String,
    pub done: usize,
    pub total: usize,
}

/// A short-lived read-only connection.
///
/// Every read command uses one of these rather than `state.conn`, so a running
/// index job — which holds the write mutex for the length of its transaction —
/// can never block the UI. Safe because the database runs in WAL mode, where
/// readers and a writer coexist.
fn read_conn() -> Result<rusqlite::Connection, String> {
    let db_path = config::db_path().map_err(|e| e.to_string())?;
    db::open_readonly(&db_path).map_err(|e| e.to_string())
}

thread_local! {
    /// One read connection per thread, kept: opening a fresh one for every
    /// command meant starting each query with a cold page cache. Commands run
    /// on a handful of reused threads, so there are only a few of these.
    static READ_CONN: std::cell::RefCell<Option<rusqlite::Connection>> = const { std::cell::RefCell::new(None) };
}

fn with_read_conn<T>(f: impl FnOnce(&rusqlite::Connection) -> Result<T, String>) -> Result<T, String> {
    READ_CONN.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(read_conn()?);
        }
        f(slot.as_ref().expect("just opened"))
    })
}

/// Run blocking work (file I/O, hashing, search) off the main thread, which
/// is where Tauri runs synchronous commands — and where a slow one freezes
/// every window.
pub(crate) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

fn worker(app: &AppHandle) -> tauri::State<'_, IndexWorker> {
    app.state::<IndexWorker>()
}

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(serde::Serialize, Clone)]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub file_kind: String,
    pub size: i64,
    pub mtime: i64,
}

#[derive(serde::Serialize, Clone)]
pub struct FolderEntry {
    pub path: String,
    pub name: String,
    /// The folder is still there: one that is gone shows in the title bar's amber chip (OCU-50).
    pub exists: bool,
}

#[derive(serde::Serialize, Clone)]
pub struct ConfigDto {
    pub log_threshold_mb: u64,
    pub stream_tail_mb: u64,
    pub ignore_patterns: Vec<String>,
    pub allowed_extensions: Vec<String>,
    pub index_extensionless: bool,
    pub show_hidden: bool,
    pub check_updates: bool,
    pub shortcuts: std::collections::BTreeMap<String, oculus::config::OwnKeys>,
}

impl ConfigDto {
    fn from_cfg(cfg: &AppConfig) -> Self {
        ConfigDto {
            log_threshold_mb: cfg.log_threshold_mb,
            stream_tail_mb: cfg.stream_tail_mb,
            ignore_patterns: cfg.ignore_patterns.clone(),
            allowed_extensions: cfg.allowed_extensions.clone(),
            index_extensionless: cfg.index_extensionless,
            show_hidden: cfg.show_hidden,
            check_updates: cfg.check_updates,
            shortcuts: cfg.shortcuts.clone(),
        }
    }
}

#[derive(serde::Serialize, Clone)]
pub struct AppVersionDto {
    pub version: &'static str,
    pub build: &'static str,
}

/// One aligned row of a side-by-side diff. `left`/`right` are the old/new line
/// text (None = filler on that side). `tag` is equal | insert | delete | replace.
#[derive(serde::Serialize, Clone)]
pub struct DiffRow {
    pub tag: &'static str,
    pub left_no: Option<u32>,
    pub right_no: Option<u32>,
    pub left: Option<String>,
    pub right: Option<String>,
}

/// Everything shown in the per-document info drawer.
#[derive(serde::Serialize, Clone)]
pub struct FileInfoDto {
    pub path: String,
    pub name: String,
    pub extension: String,
    pub size: u64,
    /// Unix seconds; None when the platform/filesystem doesn't record it.
    pub created: Option<i64>,
    pub modified: Option<i64>,
    pub accessed: Option<i64>,
    /// Unix permissions, e.g. "-rw-r--r-- (644)". Falls back to a read-only
    /// flag description on non-Unix platforms.
    pub permissions: String,
    /// Owner uid/gid (Unix only; None elsewhere).
    pub owner: Option<String>,
    pub is_binary: bool,
    /// Indexer classification: note / config / log.
    pub file_kind: String,
    /// Whether this path is in the search index.
    pub indexed: bool,
    /// None when the file is too large to hash (see MAX_HASH_BYTES).
    pub md5: Option<String>,
    pub sha256: Option<String>,
    /// Text statistics — None for binary or very large files.
    pub line_count: Option<u64>,
    pub word_count: Option<u64>,
    pub char_count: Option<u64>,
    /// "LF", "CRLF", "CR", "Mixed", or "None".
    pub line_ending: Option<String>,
}

/// A document as read for the editor.
#[derive(serde::Serialize, Clone)]
pub struct FileContentDto {
    pub text: String,
    /// The file is larger than `MAX_READ_BYTES` and only its start was read.
    pub truncated: bool,
    /// The file isn't valid UTF-8; undecodable bytes became U+FFFD.
    pub lossy: bool,
    pub size: u64,
    /// Modification time in ms since the epoch, echoed back on save to detect
    /// a file that changed on disk in the meantime.
    pub mtime: Option<i64>,
    /// Kairo may read the file but not write it: another app handed it over to view (OCU-37).
    pub read_only: bool,
}

#[derive(serde::Serialize, Clone)]
pub struct SavedDto {
    pub path: String,
    pub mtime: Option<i64>,
}

/// Why a save failed. A conflict is its own case so the UI can offer to
/// overwrite, reload or compare instead of just reporting an error.
#[derive(serde::Serialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SaveError {
    /// The file changed on disk since it was loaded.
    Conflict { disk_mtime: Option<i64> },
    Failed { message: String },
}

impl From<String> for SaveError {
    fn from(message: String) -> Self {
        SaveError::Failed { message }
    }
}

/// Broadcast after every save, so other panes and windows showing the file can
/// pick up the new text.
#[derive(serde::Serialize, Clone)]
pub struct FileSavedEvent {
    pub path: String,
    pub mtime: Option<i64>,
    /// Label of the window that saved it.
    pub window: String,
}

#[derive(serde::Serialize, Clone)]
pub struct DiffResult {
    pub rows: Vec<DiffRow>,
    pub truncated: bool,
    /// Lines only on the right, and only on the left, in the whole texts.
    pub added: usize,
    pub removed: usize,
    pub a_lines: usize,
    pub b_lines: usize,
}

// ---------------------------------------------------------------------------
// Commands — app info
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_app_version() -> AppVersionDto {
    AppVersionDto {
        version: env!("CARGO_PKG_VERSION"),
        build:   env!("BUILD_NUMBER"),
    }
}

// ---------------------------------------------------------------------------
// Commands — folders
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_folders() -> Result<Vec<FolderEntry>, String> {
    with_read_conn(|conn| {
    let mut stmt = conn
        .prepare_cached("SELECT path FROM indexed_folders ORDER BY sort_order, path")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map([], |row| {
            let path: String = row.get(0)?;
            let name = std::path::Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone());
            let exists = std::path::Path::new(&path).is_dir();
            Ok(FolderEntry { path, name, exists })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
    })
}

#[tauri::command]
pub fn index_folder(path: String, app_handle: AppHandle, state: State<AppState>) -> Result<(), String> {
    let folder = state.policy.check_index_folder(&path)?;
    add_source(&app_handle, &state, folder)
}

/// Make `folder` (canonical, already vetted) an indexed folder and start its scan.
///
/// Indexed folders inside it are folded in: they stop being folders of their
/// own (it covers their files, which stay indexed), and it takes the place in
/// the list of the first of them.
pub fn add_source(app_handle: &AppHandle, state: &AppState, folder: std::path::PathBuf) -> Result<(), String> {
    state.policy.add_root(&folder);
    // Registered right away, so a reorder that follows (the Settings window
    // re-points a folder with remove + index + set order) finds the row; the
    // scan itself runs on the indexing worker.
    let folded = {
        let mut conn = state.conn.lock().unwrap();
        register_folder(&mut conn, &folder).map_err(|e| e.to_string())?
    };
    for inner in &folded {
        state.policy.remove_root(Path::new(inner));
    }
    if !folded.is_empty() {
        let _ = app_handle.emit("index_updated", ());
    }
    worker(app_handle).submit(Job::Folder(folder));
    Ok(())
}

/// Add `folder` to `indexed_folders`, folding in the folders already listed
/// that sit inside it. Returns those, as they were stored.
fn register_folder(conn: &mut rusqlite::Connection, folder: &Path) -> rusqlite::Result<Vec<String>> {
    let tx = conn.transaction()?;
    let rows: Vec<(String, i64)> = {
        let mut stmt = tx.prepare("SELECT path, sort_order FROM indexed_folders")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.filter_map(|r| r.ok()).collect()
    };
    let inside = |raw: &str| {
        let p = Path::new(raw);
        let p = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        p != folder && p.starts_with(folder)
    };
    let folded: Vec<(String, i64)> = rows.into_iter().filter(|(p, _)| inside(p)).collect();
    for (p, _) in &folded {
        tx.execute("DELETE FROM indexed_folders WHERE path = ?1", [p])?;
    }
    let path = folder.to_string_lossy();
    match folded.iter().map(|f| f.1).min() {
        Some(order) => tx.execute(
            "INSERT OR IGNORE INTO indexed_folders (path, sort_order) VALUES (?1, ?2)",
            rusqlite::params![path.as_ref(), order],
        )?,
        None => tx.execute(
            "INSERT OR IGNORE INTO indexed_folders (path, sort_order) \
             VALUES (?1, (SELECT COALESCE(MAX(sort_order), -1) + 1 FROM indexed_folders))",
            [path.as_ref()],
        )?,
    };
    tx.commit()?;
    Ok(folded.into_iter().map(|f| f.0).collect())
}

#[cfg(test)]
mod register_tests {
    use super::*;

    fn conn() -> rusqlite::Connection {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE indexed_folders (id INTEGER PRIMARY KEY AUTOINCREMENT, \
             path TEXT NOT NULL UNIQUE, sort_order INTEGER NOT NULL DEFAULT 0);",
        )
        .unwrap();
        c
    }

    fn listed(c: &rusqlite::Connection) -> Vec<String> {
        let mut stmt = c.prepare("SELECT path FROM indexed_folders ORDER BY sort_order, path").unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    #[test]
    fn a_folder_holding_sources_takes_their_place() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        for d in ["docs", "proj/a", "proj/b", "proj-other"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        let s = |d: &str| base.join(d).to_string_lossy().into_owned();
        let mut c = conn();
        for d in ["docs", "proj/b", "proj-other", "proj/a"] {
            assert!(register_folder(&mut c, &base.join(d)).unwrap().is_empty());
        }
        let mut folded = register_folder(&mut c, &base.join("proj")).unwrap();
        folded.sort();
        assert_eq!(folded, vec![s("proj/a"), s("proj/b")]);
        // proj sits where proj/b was; proj-other (a name sharing the prefix) stays.
        assert_eq!(listed(&c), vec![s("docs"), s("proj"), s("proj-other")]);
        // Adding it again changes nothing.
        assert!(register_folder(&mut c, &base.join("proj")).unwrap().is_empty());
        assert_eq!(listed(&c).len(), 3);
    }
}

#[tauri::command]
pub fn remove_folder(
    path: String,
    state: State<AppState>,
    app_handle: AppHandle,
) -> Result<(), String> {
    // Unregistered now (the folder list updates at once); its rows are purged
    // by the indexing worker, after any scan of it still in progress.
    state
        .conn
        .lock()
        .unwrap()
        .execute("DELETE FROM indexed_folders WHERE path = ?1", [&path])
        .map_err(|e| e.to_string())?;
    state.policy.remove_root(Path::new(&path));
    worker(&app_handle).submit(Job::RemoveFolder(path));
    let _ = app_handle.emit("index_updated", ());
    Ok(())
}

/// Persist a user-defined folder order. `paths` is the full list in the order
/// the user arranged it; anything already in the table but missing from the
/// list keeps its previous position relative to the end (it is simply not
/// touched, so a concurrent add can't be silently reordered away).
#[tauri::command]
pub fn set_folder_order(
    paths: Vec<String>,
    state: State<AppState>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let mut conn = state.conn.lock().unwrap();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    for (i, path) in paths.iter().enumerate() {
        tx.execute(
            "UPDATE indexed_folders SET sort_order = ?1 WHERE path = ?2",
            rusqlite::params![i as i64, path],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    // Same signal the indexing jobs use — the main window reloads its folder
    // list on it, so the sidebar reorders without any extra plumbing.
    let _ = app_handle.emit("index_updated", ());
    Ok(())
}

/// View › Refresh Index: scan every indexed folder now.
#[tauri::command]
pub fn reindex_all(app_handle: AppHandle) -> Result<(), String> {
    worker(&app_handle).submit(Job::Refresh);
    Ok(())
}

// ---------------------------------------------------------------------------
// Commands — files
// ---------------------------------------------------------------------------

/// The file list, as columns: no per-row keys and no `name` (the client takes
/// it from the path), so a 50k-file index is a few MB over IPC, not tens.
#[derive(serde::Serialize, Default)]
pub struct FileColumns {
    pub paths: Vec<String>,
    /// Index into `kind_names` per file.
    pub kinds: Vec<u8>,
    pub kind_names: Vec<String>,
    pub sizes: Vec<i64>,
    pub mtimes: Vec<i64>,
    /// More files matched than `MAX_TREE_FILES`; the tree is incomplete.
    pub truncated: bool,
}

/// A safety bound, not a working limit: the old 10,000 cap silently dropped
/// whole folders from the tree on large indexes.
const MAX_TREE_FILES: i64 = 500_000;

#[tauri::command]
pub async fn get_files(folder_prefix: Option<String>) -> Result<FileColumns, String> {
    blocking(move || with_read_conn(|conn| {
        let (sql, prefix) = match &folder_prefix {
            Some(p) => (
                "SELECT path, COALESCE(file_kind, 'unknown'), COALESCE(size, 0), COALESCE(mtime, 0) \
                 FROM files WHERE path >= ?1 || '/' AND path < ?1 || '0' ORDER BY path LIMIT ?2",
                p.clone(),
            ),
            None => (
                "SELECT path, COALESCE(file_kind, 'unknown'), COALESCE(size, 0), COALESCE(mtime, 0) \
                 FROM files WHERE ?1 = ?1 ORDER BY path LIMIT ?2",
                String::new(),
            ),
        };
        let mut stmt = conn.prepare_cached(sql).map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query(rusqlite::params![prefix, MAX_TREE_FILES + 1])
            .map_err(|e| e.to_string())?;
        let mut out = FileColumns::default();
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            if out.paths.len() as i64 == MAX_TREE_FILES {
                out.truncated = true;
                break;
            }
            let kind = row.get_ref(1).map_err(|e| e.to_string())?.as_str().unwrap_or("unknown");
            let k = match out.kind_names.iter().position(|n| n == kind) {
                Some(i) => i,
                None => {
                    out.kind_names.push(kind.to_string());
                    out.kind_names.len() - 1
                }
            };
            out.paths.push(row.get(0).map_err(|e| e.to_string())?);
            out.kinds.push(u8::try_from(k).unwrap_or(u8::MAX));
            out.sizes.push(row.get(2).map_err(|e| e.to_string())?);
            out.mtimes.push(row.get(3).map_err(|e| e.to_string())?);
        }
        Ok(out)
    }))
    .await
}

/// The newest files in `folders`, by creation date (see `oculus::recent`).
#[tauri::command]
pub async fn recent_files(
    folders: Vec<String>,
    include_repos: bool,
    limit: usize,
) -> Result<oculus::recent::Recent, String> {
    blocking(move || {
        with_read_conn(|conn| {
            let home = oculus::recent::home();
            oculus::recent::newest(conn, &folders, home.as_deref(), include_repos, limit.min(50))
                .map_err(|e| e.to_string())
        })
    })
    .await
}

/// Each search bumps this; a running search whose number is no longer current
/// stops scanning logs — the user has typed on and its results are moot.
static SEARCHES: search::SearchGeneration = search::SearchGeneration::new();

#[tauri::command]
pub async fn search_files(
    query: String,
    options: Option<search::SearchOptions>,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> Result<search::SearchOutcome, String> {
    let mine = SEARCHES.next();
    if query.trim().is_empty() {
        return Ok(search::SearchOutcome::default());
    }
    let cfg = state.app_cfg.lock().unwrap().to_index_config();
    let opts = options.unwrap_or_default();
    blocking(move || {
        let (query, _, only) = labels::narrow(&app_handle, &query, &opts)?;
        with_read_conn(|conn| {
            search::search_in(conn, &query, &opts, only.as_ref(), &cfg, &|| SEARCHES.current() != mine)
                .map_err(|e| e.to_string())
        })
    })
    .await
}

// ── Find All (see oculus::find) ──────────────────────────────────────────────

/// Where a Find All looks.
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FindScope {
    /// The indexed folders.
    Indexed,
    /// The documents open in the window, as their text is now.
    Open { docs: Vec<find::Doc> },
    /// A folder on disk the user picked (Folder…), read directly.
    Folder { path: String },
}

/// A search's results, kept so the report (and, later, a replace) can use
/// them without the webview sending them back.
struct FindJob {
    id: u64,
    window: String,
    cancel: Arc<AtomicBool>,
    request: find::FindRequest,
    roots: Vec<String>,
    files: Vec<find::FileHits>,
    stats: Option<find::FindStats>,
    /// For a folder-on-disk search: the folder.
    folder: Option<std::path::PathBuf>,
}

/// The latest few searches (each holds at most `find::MAX_HITS` hits).
static FIND_JOBS: Mutex<Vec<FindJob>> = Mutex::new(Vec::new());
const KEEP_FIND_JOBS: usize = 4;
static NEXT_FIND: AtomicU64 = AtomicU64::new(1);

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct FindBatch {
    job: u64,
    files: Vec<find::FileHits>,
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct FindDone {
    job: u64,
    stats: Option<find::FindStats>,
    error: Option<String>,
}

fn with_find_job<T>(job: u64, f: impl FnOnce(&mut FindJob) -> T) -> Option<T> {
    FIND_JOBS.lock().unwrap().iter_mut().find(|j| j.id == job).map(f)
}

/// Collects found files into the job and sends them to the window in batches:
/// often enough to show progress, not so often that the webview drowns.
struct FindBatcher {
    window: WebviewWindow,
    job: u64,
    pending: Vec<find::FileHits>,
    pending_hits: usize,
    last: std::time::Instant,
    last_progress: std::time::Instant,
}

impl find::Sink for FindBatcher {
    fn file(&mut self, f: find::FileHits) {
        self.push(f);
    }
    fn progress(&mut self, stats: &find::FindStats) {
        if self.last_progress.elapsed().as_millis() < 250 {
            return;
        }
        self.last_progress = std::time::Instant::now();
        self.flush();
        let _ = self.window.emit_to(
            self.window.label(),
            "find-progress",
            FindDone { job: self.job, stats: Some(stats.clone()), error: None },
        );
    }
}

impl FindBatcher {
    fn push(&mut self, f: find::FileHits) {
        with_find_job(self.job, |j| j.files.push(f.clone()));
        self.pending_hits += f.hits.len();
        self.pending.push(f);
        if self.pending.len() >= 25 || self.pending_hits >= 2000 || self.last.elapsed().as_millis() >= 150 {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let files = std::mem::take(&mut self.pending);
        self.pending_hits = 0;
        self.last = std::time::Instant::now();
        let _ = self.window.emit_to(self.window.label(), "find-batch", FindBatch { job: self.job, files });
    }
}

fn indexed_roots(conn: &rusqlite::Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn.prepare_cached("SELECT path FROM indexed_folders").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

/// Start a Find All. Returns its job id at once; results arrive as
/// `find-batch` events and the end as `find-done`. A new search from the same
/// window stops the one before it.
#[tauri::command]
pub fn find_start(
    mut request: find::FindRequest,
    scope: FindScope,
    window: WebviewWindow,
    state: State<AppState>,
) -> Result<u64, String> {
    // A broken regex or pattern, or a label there is not, is reported here, before anything runs.
    let (query, names, only) = labels::narrow(window.app_handle(), &request.query, &request.options)?;
    request = find::FindRequest { query, labels: names, only: only.map(Arc::new), ..request };
    if search::query_matchers(&request.query, &request.options).map_err(|e| e.to_string())?.is_empty() {
        return Err(if request.only.is_some() { "Type what to find too: a label alone only narrows it" } else { "Nothing to find" }.into());
    }
    find::PathFilter::new(&request.include, &request.exclude, &[]).map_err(|e| e.to_string())?;
    request.log_filter()?;
    // A folder on disk must be one the user picked (or inside an indexed one).
    let folder = match &scope {
        FindScope::Folder { path } => {
            let p = Path::new(path).canonicalize().map_err(|e| format!("{path}: {e}"))?;
            if !p.is_dir() {
                return Err(format!("Not a folder: {path}"));
            }
            if !state.policy.covers(&p) {
                return Err("Choose the folder with Folder… first".into());
            }
            Some(p)
        }
        _ => None,
    };

    let id = NEXT_FIND.fetch_add(1, Ordering::SeqCst);
    let cancel = Arc::new(AtomicBool::new(false));
    let label = window.label().to_string();
    {
        let mut jobs = FIND_JOBS.lock().unwrap();
        for j in jobs.iter().filter(|j| j.window == label) {
            j.cancel.store(true, Ordering::SeqCst);
        }
        jobs.push(FindJob {
            id,
            window: label,
            cancel: cancel.clone(),
            request: request.clone(),
            roots: Vec::new(),
            files: Vec::new(),
            stats: None,
            folder: folder.clone(),
        });
        let excess = jobs.len().saturating_sub(KEEP_FIND_JOBS);
        jobs.drain(..excess);
    }
    let cfg = state.app_cfg.lock().unwrap().to_index_config();

    tauri::async_runtime::spawn_blocking(move || {
        let cancelled = move || cancel.load(Ordering::SeqCst);
        let mut batcher = FindBatcher {
            window: window.clone(),
            job: id,
            pending: Vec::new(),
            pending_hits: 0,
            last: std::time::Instant::now(),
            last_progress: std::time::Instant::now(),
        };
        // `folder` is set exactly for a folder-on-disk search.
        let result = if let Some(dir) = &folder {
            // Paths in the report are shown relative to the folder.
            with_find_job(id, |j| j.roots = vec![dir.to_string_lossy().into_owned()]);
            find::find_folder(dir, &request, &cancelled, &mut batcher).map_err(|e| e.to_string())
        } else {
            with_read_conn(|conn| {
                let roots = indexed_roots(conn)?;
                with_find_job(id, |j| j.roots = roots.clone());
                match scope {
                    FindScope::Open { docs } => find::find_in_docs(&docs, &request, &roots, &cancelled, &mut batcher),
                    _ => find::find_indexed(conn, &request, &roots, &cfg, &cancelled, &mut batcher),
                }
                .map_err(|e| e.to_string())
            })
        };
        batcher.flush();
        let done = match result {
            Ok(stats) => {
                with_find_job(id, |j| j.stats = Some(stats.clone()));
                FindDone { job: id, stats: Some(stats), error: None }
            }
            Err(e) => FindDone { job: id, stats: None, error: Some(e) },
        };
        let _ = window.emit_to(window.label(), "find-done", done);
    });
    Ok(id)
}

/// Stop a Find All (what it found so far stays).
#[tauri::command]
pub fn find_cancel(job: u64) {
    with_find_job(job, |j| j.cancel.store(true, Ordering::SeqCst));
}

fn find_report_text(job: u64, format: &str, info: &find::ReportInfo) -> Result<String, String> {
    with_find_job(job, |j| {
        let stats = j.stats.clone().ok_or("The search is still running")?;
        Ok(match format {
            "csv" => find::report_csv(&j.files),
            "json" => find::report_json(&j.request, info, &stats, &j.files),
            _ => find::report_markdown(&j.request, info, &stats, &j.files, &j.roots),
        })
    })
    .unwrap_or_else(|| Err("These results are no longer available: search again".into()))
}

/// A finished search as a report: "md", "csv" or "json".
#[tauri::command]
pub fn find_report(job: u64, format: String, info: find::ReportInfo) -> Result<String, String> {
    find_report_text(job, &format, &info)
}

/// Reports older than this are removed when a new one is written.
const REPORT_DAYS: u64 = 30;

/// Write a finished search's Markdown report to the reports folder (outside
/// the indexed folders) and return its path, for opening in a tab.
#[tauri::command]
pub fn write_find_report(job: u64, info: find::ReportInfo, state: State<AppState>) -> Result<String, String> {
    let text = find_report_text(job, "md", &info)?;
    let query = with_find_job(job, |j| j.request.query.clone()).unwrap_or_default();
    let dir = config::reports_dir().map_err(|e| e.to_string())?;

    // Old reports go; a report someone wants to keep can be saved elsewhere.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let max_age = std::time::Duration::from_secs(REPORT_DAYS * 24 * 3600);
        for e in entries.flatten() {
            let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
            if old.is_some_and(|age| age > max_age) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    let clean = |s: &str, max: usize| -> String {
        let s: String = s
            .chars()
            .map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c })
            .collect();
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        s.chars().take(max).collect::<String>().trim().to_string()
    };
    let stem = format!("Find results — {} — {}", clean(&query, 40), clean(&info.when.replace(':', ""), 20));
    let mut path = dir.join(format!("{stem}.md"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).md"));
        n += 1;
    }
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    // The folder, once: every report in it can then be opened.
    grant_path(&state, &dir);
    Ok(path.to_string_lossy().into_owned())
}

// ── Replace across files (see oculus::replace, oculus::journal) ──────────────

/// A hit left out of Replace All.
#[derive(serde::Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct HitRef {
    path: String,
    line: u32,
    col: u32,
}

#[derive(serde::Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceArgs {
    /// The Find All whose hits are replaced.
    job: u64,
    replacement: String,
    preserve_case: bool,
    #[serde(default)]
    excluded_files: Vec<String>,
    #[serde(default)]
    excluded_hits: Vec<HitRef>,
    /// The window's open documents, as their text is now: these are changed in
    /// their tabs (the user saves them), never on disk.
    #[serde(default)]
    buffers: Vec<find::Doc>,
}

/// What Replace All does, or did, to one file.
#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileOutcome {
    path: String,
    /// "write" (on disk), "buffer" (in its open tab), "skip" (with a reason) or "excluded".
    outcome: &'static str,
    count: usize,
    reason: Option<String>,
    /// For "buffer", after applying: the document's new text.
    text: Option<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceResult {
    files: Vec<FileOutcome>,
    /// Matches replaced (or, for a plan, to be replaced).
    replaced: usize,
    /// The journal batch, when files were written: undo with `replace_undo`.
    journal: Option<String>,
    /// A folder outside the indexed ones whose files Replace All may not change
    /// yet: allow it with `allow_replace_in`.
    approval: Option<String>,
}

/// Skip reason for a file in a folder not (yet) allowed for Replace All.
const NOT_ALLOWED: &str = "Kairo may not change files in this folder yet";

/// Whether Replace All may write `p` (canonical): inside an indexed folder,
/// or one the user allowed.
fn replace_allowed(p: &Path, state: &AppState) -> bool {
    if state.policy.indexed(p) {
        return true;
    }
    let cfg = state.app_cfg.lock().unwrap();
    cfg.replace_folders.iter().any(|f| p.starts_with(f))
}

/// Let Replace All change files in a picked folder outside the indexed ones —
/// asked in a native dialog, so the page can't answer it for the user.
#[tauri::command]
pub async fn allow_replace_in(folder: String, window: WebviewWindow, state: State<'_, AppState>) -> Result<bool, String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let dir = Path::new(&folder).canonicalize().map_err(|e| format!("{folder}: {e}"))?;
    if !dir.is_dir() || !state.policy.covers(&dir) {
        return Err(format!("Not a folder you picked: {folder}"));
    }
    if replace_allowed(&dir, &state) {
        return Ok(true);
    }
    let dialog = window
        .dialog()
        .message(format!(
            "{}\n\nThis folder isn't indexed. Allow Replace All to change files in it? Each change can be undone from Edit › Replace History for 7 days.",
            dir.display()
        ))
        .title("Allow changes in this folder?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Allow".into(), "Cancel".into()))
        .parent(&window);
    let allowed = tauri::async_runtime::spawn_blocking(move || dialog.blocking_show())
        .await
        .map_err(|e| e.to_string())?;
    if allowed {
        let d = dir.to_string_lossy().into_owned();
        state.change_config(|cfg| {
            if !cfg.replace_folders.contains(&d) {
                cfg.replace_folders.push(d);
            }
        })?;
    }
    Ok(allowed)
}

/// One file's replacement, worked out but not yet applied.
struct Worked {
    outcome: FileOutcome,
    before: String,
    after: String,
    /// Where it is on disk and its mtime when read (for "write").
    disk: Option<(std::path::PathBuf, Option<i64>)>,
}

/// Text written over an Excel file would destroy it.
const EXCEL_READ_ONLY: &str = "An Excel file: Kairo searches it but doesn't change it";

/// A file's text for replacing in it: only what Kairo could write back whole.
fn read_for_replace(path: &str, state: &AppState) -> Result<(String, std::path::PathBuf, Option<i64>), String> {
    let p = state.policy.check_write(path)?;
    if oculus::workbook::is_workbook(&p) {
        return Err(EXCEL_READ_ONLY.into());
    }
    let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
    if meta.len() > MAX_READ_BYTES {
        return Err("Larger than 8 MB: Kairo searches it but doesn't change it".into());
    }
    let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "Not UTF-8: Kairo searches it but doesn't change it".to_string())?;
    Ok((text, p, mtime_ms(&meta)))
}

/// Work out Replace All for a search's files (or just `only`).
fn work_out(args: &ReplaceArgs, only: Option<&str>, state: &AppState) -> Result<Vec<Worked>, String> {
    let (request, files) = with_find_job(args.job, |j| {
        if j.stats.is_none() {
            Err("The search is still running".to_string())
        } else {
            Ok((j.request.clone(), j.files.clone()))
        }
    })
    .unwrap_or_else(|| Err("These results are no longer available: search again".into()))?;
    let matchers = search::query_matchers(&request.query, &request.options).map_err(|e| e.to_string())?;
    let tpl = oculus::replace::Template::parse(&args.replacement, request.options.regex);
    let logs = request.log_filter()?;
    let excluded: std::collections::HashSet<&str> = args.excluded_files.iter().map(String::as_str).collect();
    let mut skips: std::collections::HashMap<&str, std::collections::HashSet<oculus::replace::HitAt>> =
        std::collections::HashMap::new();
    for h in &args.excluded_hits {
        skips.entry(h.path.as_str()).or_default().insert((h.line, h.col));
    }
    let buffers: std::collections::HashMap<&str, &str> =
        args.buffers.iter().map(|d| (d.path.as_str(), d.text.as_str())).collect();

    let mut counter = 0usize;
    let mut out = Vec::new();
    for f in &files {
        if only.is_some_and(|p| p != f.path) {
            continue;
        }
        let mut w = Worked {
            outcome: FileOutcome { path: f.path.clone(), outcome: "skip", count: 0, reason: None, text: None },
            before: String::new(),
            after: String::new(),
            disk: None,
        };
        if excluded.contains(f.path.as_str()) {
            w.outcome.outcome = "excluded";
            out.push(w);
            continue;
        }
        if f.source == find::FileSource::Log {
            w.outcome.reason = Some("A large file: Kairo searches it but doesn't change it".into());
            out.push(w);
            continue;
        }
        let (text, disk) = match buffers.get(f.path.as_str()) {
            Some(t) => (t.to_string(), None),
            None => match read_for_replace(&f.path, state) {
                Ok((_, p, _)) if !replace_allowed(&p, state) => {
                    w.outcome.reason = Some(NOT_ALLOWED.into());
                    out.push(w);
                    continue;
                }
                Ok((t, p, m)) => (t, Some((p, m))),
                Err(reason) => {
                    w.outcome.reason = Some(reason);
                    out.push(w);
                    continue;
                }
            },
        };
        let listed: Vec<oculus::replace::HitAt> = f.hits.iter().map(|h| (h.line, h.col)).collect();
        let skip = skips.get(f.path.as_str()).cloned().unwrap_or_default();
        // The same hits the search listed: kept to its syntax scope and log filter, if it had them.
        let ranges = match find::doc_ranges(&f.path, &text, &matchers, request.syntax, &logs) {
            Ok(r) => r,
            Err(find::Leave::NoSyntax) => {
                w.outcome.reason = Some("Kairo can't tell code from comments in this kind of file".into());
                out.push(w);
                continue;
            }
            Err(find::Leave::NotLog) => {
                w.outcome.reason = Some("Not a log".into());
                out.push(w);
                continue;
            }
        };
        match oculus::replace::replace_hits(&text, &ranges, &matchers, f.total, &listed, &skip, &tpl, args.preserve_case, &mut counter) {
            Err(reason) => w.outcome.reason = Some(format!("{reason}: search again to include it")),
            Ok(r) if r.count == 0 => w.outcome.outcome = "excluded",
            Ok(r) => {
                w.outcome.outcome = if disk.is_some() { "write" } else { "buffer" };
                w.outcome.count = r.count;
                w.before = text;
                w.after = r.text;
                w.disk = disk;
            }
        }
        out.push(w);
    }
    Ok(out)
}

fn result_of(worked: Vec<Worked>, journal: Option<String>, job: u64) -> ReplaceResult {
    let replaced = worked.iter().filter(|w| matches!(w.outcome.outcome, "write" | "buffer")).map(|w| w.outcome.count).sum();
    let needs = worked.iter().any(|w| w.outcome.reason.as_deref() == Some(NOT_ALLOWED));
    let approval = if needs {
        with_find_job(job, |j| j.folder.as_ref().map(|f| f.to_string_lossy().into_owned())).flatten()
    } else {
        None
    };
    ReplaceResult { files: worked.into_iter().map(|w| w.outcome).collect(), replaced, journal, approval }
}

/// What Replace All would do, file by file — nothing is changed.
#[tauri::command]
pub async fn replace_plan(args: ReplaceArgs, app: AppHandle) -> Result<ReplaceResult, String> {
    blocking(move || Ok(result_of(work_out(&args, None, &app.state::<AppState>())?, None, args.job))).await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    before: String,
    after: String,
    /// Why the file wouldn't be changed, if it wouldn't.
    reason: Option<String>,
}

/// One file before and after Replace All, for the diff view.
#[tauri::command]
pub async fn replace_preview_file(args: ReplaceArgs, path: String, app: AppHandle) -> Result<FilePreview, String> {
    blocking(move || {
        let mut worked = work_out(&args, Some(&path), &app.state::<AppState>())?;
        let w = worked.pop().ok_or("That file isn't among the results")?;
        Ok(FilePreview { before: w.before, after: w.after, reason: w.outcome.reason })
    })
    .await
}

/// Carry out worked-out changes: open documents get their new text back (for
/// the window to put in their tabs); files on disk are written — each only if
/// unchanged since it was read, its original kept in the journal first.
/// Returns the journal batch, if anything was written.
fn commit_worked(worked: &mut [Worked], window: &WebviewWindow, query: &str, replacement: &str) -> Result<Option<String>, String> {
    let root = config::journal_dir().map_err(|e| e.to_string())?;
    oculus::journal::prune(&root);
    let mut journal = oculus::journal::Writer::create(&root, query, replacement).map_err(|e| e.to_string())?;
    for w in worked.iter_mut() {
        match w.outcome.outcome {
            "buffer" => w.outcome.text = Some(std::mem::take(&mut w.after)),
            "write" => {
                let Some((p, mtime)) = w.disk.clone() else { continue };
                // Changed between reading it and now: leave it.
                let now = std::fs::metadata(&p).ok().and_then(|m| mtime_ms(&m));
                if now != mtime {
                    w.outcome.outcome = "skip";
                    w.outcome.reason = Some("Changed while replacing: search again to include it".into());
                    continue;
                }
                if let Err(e) = journal.keep(&w.outcome.path, w.before.as_bytes(), &w.after, w.outcome.count) {
                    w.outcome.outcome = "skip";
                    w.outcome.reason = Some(format!("Couldn't keep a copy to undo with: {e}"));
                    continue;
                }
                match write_text(&p, &w.after) {
                    Ok(m) => emit_saved(window, &w.outcome.path, m),
                    Err(e) => {
                        w.outcome.outcome = "skip";
                        w.outcome.reason = Some(e.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    journal.finish().map_err(|e| e.to_string())
}

/// Replace All: write the changed files (each unchanged since the search, its
/// original kept in the journal first), and return the new text of the open
/// documents for the window to put in their tabs.
#[tauri::command]
pub async fn replace_apply(args: ReplaceArgs, window: WebviewWindow, app: AppHandle) -> Result<ReplaceResult, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let query = with_find_job(args.job, |j| j.request.query.clone()).unwrap_or_default();
        let mut worked = work_out(&args, None, &state)?;
        let id = commit_worked(&mut worked, &window, &query, &args.replacement)?;
        Ok(result_of(worked, id, args.job))
    })
    .await
}

/// A line edited in Find All's results.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineEditDto {
    path: String,
    line: u32,
    old: String,
    new: String,
}

/// Write lines edited in the results back to their files: each file only if
/// every edited line still reads as the search found it. Same rules as Replace
/// All: open documents change in their tabs; files on disk are written with
/// their originals in the journal (Undo, Replace History).
#[tauri::command]
pub async fn apply_line_edits(
    edits: Vec<LineEditDto>,
    buffers: Vec<find::Doc>,
    window: WebviewWindow,
    app: AppHandle,
) -> Result<ReplaceResult, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let mut by_file: Vec<(String, Vec<&LineEditDto>)> = Vec::new();
        for e in &edits {
            match by_file.iter_mut().find(|(p, _)| *p == e.path) {
                Some((_, v)) => v.push(e),
                None => by_file.push((e.path.clone(), vec![e])),
            }
        }
        let buffers: std::collections::HashMap<&str, &str> =
            buffers.iter().map(|d| (d.path.as_str(), d.text.as_str())).collect();
        let mut worked = Vec::new();
        for (path, list) in by_file {
            let mut w = Worked {
                outcome: FileOutcome { path: path.clone(), outcome: "skip", count: 0, reason: None, text: None },
                before: String::new(),
                after: String::new(),
                disk: None,
            };
            let (text, disk) = match buffers.get(path.as_str()) {
                Some(t) => (t.to_string(), None),
                None => match read_for_replace(&path, &state) {
                    Ok((_, p, _)) if !replace_allowed(&p, &state) => {
                        w.outcome.reason = Some(NOT_ALLOWED.into());
                        worked.push(w);
                        continue;
                    }
                    Ok((t, p, m)) => (t, Some((p, m))),
                    Err(reason) => {
                        w.outcome.reason = Some(reason);
                        worked.push(w);
                        continue;
                    }
                },
            };
            let le: Vec<oculus::replace::LineEdit> = list
                .iter()
                .map(|e| oculus::replace::LineEdit { line: e.line, old: &e.old, new: &e.new })
                .collect();
            match oculus::replace::edit_lines(&text, &le) {
                Err(reason) => w.outcome.reason = Some(reason),
                Ok((_, 0)) => w.outcome.outcome = "excluded",
                Ok((after, n)) => {
                    w.outcome.outcome = if disk.is_some() { "write" } else { "buffer" };
                    w.outcome.count = n;
                    w.before = text;
                    w.after = after;
                    w.disk = disk;
                }
            }
            worked.push(w);
        }
        let n = worked.iter().filter(|w| w.outcome.outcome == "write").map(|w| w.outcome.count).sum::<usize>();
        let label = format!("{n} edited line{}", if n == 1 { "" } else { "s" });
        let id = commit_worked(&mut worked, &window, "(edited in the results)", &label)?;
        let replaced = worked.iter().filter(|w| matches!(w.outcome.outcome, "write" | "buffer")).map(|w| w.outcome.count).sum();
        Ok(ReplaceResult { files: worked.into_iter().map(|w| w.outcome).collect(), replaced, journal: id, approval: None })
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoResult {
    files: Vec<oculus::journal::UndoFile>,
    restored: usize,
}

/// Undo a Replace All batch: files still as it left them get their text back.
#[tauri::command]
pub async fn replace_undo(journal: String, window: WebviewWindow, app: AppHandle) -> Result<UndoResult, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let root = config::journal_dir().map_err(|e| e.to_string())?;
        let files = oculus::journal::undo(&root, &journal, |path, text| {
            let p = state.policy.check_write(path)?;
            let mtime = write_text(&p, text).map_err(|e| e.to_string())?;
            emit_saved(&window, path, mtime);
            Ok(())
        })
        .map_err(|e| e.to_string())?;
        let restored = files.iter().filter(|f| f.restored).count();
        Ok(UndoResult { files, restored })
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceBatchDto {
    id: String,
    when_ms: i64,
    query: String,
    replacement: String,
    files: usize,
    replaced: usize,
    undone: bool,
}

/// Replace All batches that can still be undone or looked at, newest first.
#[tauri::command]
pub fn replace_history() -> Result<Vec<ReplaceBatchDto>, String> {
    let root = config::journal_dir().map_err(|e| e.to_string())?;
    Ok(oculus::journal::list(&root)
        .into_iter()
        .map(|b| ReplaceBatchDto {
            replaced: b.replaced(),
            files: b.files.len(),
            id: b.id,
            when_ms: b.when_ms,
            query: b.query,
            replacement: b.replacement,
            undone: b.undone,
        })
        .collect())
}

// ── Replace recipes (see oculus::recipe) ────────────────────────────────────

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeArgs {
    name: String,
    steps: Vec<oculus::recipe::Step>,
    scope: FindScope,
    #[serde(default)]
    include: String,
    #[serde(default)]
    exclude: String,
    #[serde(default)]
    no_ignore: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    max_file_mb: u32,
    /// The window's open documents: changed in their tabs, never on disk.
    #[serde(default)]
    buffers: Vec<find::Doc>,
}

/// The files a recipe could change: those in its scope where a step finds something.
fn recipe_candidates(
    args: &RecipeArgs,
    steps: &[oculus::recipe::Compiled],
    buffers: &std::collections::HashMap<&str, &str>,
    state: &AppState,
) -> Result<(Vec<String>, Option<std::path::PathBuf>), String> {
    let mut out: Vec<String> = Vec::new();
    match &args.scope {
        FindScope::Open { .. } => {
            let filter = find::PathFilter::new(&args.include, &args.exclude, &[]).map_err(|e| e.to_string())?;
            for (path, text) in buffers {
                if filter.allows(path) && oculus::recipe::touches(text, steps) {
                    out.push(path.to_string());
                }
            }
            out.sort();
            Ok((out, None))
        }
        FindScope::Indexed => with_read_conn(|conn| {
            let roots = indexed_roots(conn)?;
            let filter = find::PathFilter::new(&args.include, &args.exclude, &roots).map_err(|e| e.to_string())?;
            let mut stmt = conn
                .prepare("SELECT id, path FROM files ORDER BY path")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                .map_err(|e| e.to_string())?;
            let files: Vec<(i64, String)> =
                rows.filter_map(|r| r.ok()).filter(|(_, path)| filter.allows(path)).collect();
            oculus::text::for_each_chunk(
                conn,
                &files,
                |(id, _)| *id,
                // An open document is judged by its text now, not the index's copy.
                |(_, path), content| {
                    oculus::recipe::touches(buffers.get(path.as_str()).copied().unwrap_or(content.as_str()), steps)
                },
                |(_, path), touched| {
                    if touched {
                        out.push(path.clone());
                    }
                    true
                },
            )
            .map_err(|e| e.to_string())?;
            Ok((out, None))
        }),
        FindScope::Folder { path } => {
            let dir = Path::new(path).canonicalize().map_err(|e| format!("{path}: {e}"))?;
            if !dir.is_dir() || !state.policy.covers(&dir) {
                return Err("Choose the folder with Folder… first".into());
            }
            let req = find::FindRequest { no_ignore: args.no_ignore, hidden: args.hidden, max_file_mb: args.max_file_mb, ..Default::default() };
            let root_s = dir.to_string_lossy().into_owned();
            let filter = find::PathFilter::new(&args.include, &args.exclude, std::slice::from_ref(&root_s)).map_err(|e| e.to_string())?;
            // Only files Kairo could write back whole are worth reading.
            let max = find::max_file_bytes(&req).min(MAX_READ_BYTES);
            for e in find::folder_walker(&dir, &req).flatten() {
                if !e.file_type().is_some_and(|t| t.is_file()) {
                    continue;
                }
                let p = e.path().to_string_lossy().into_owned();
                if !filter.allows(&p) || e.metadata().map(|m| m.len()).unwrap_or(u64::MAX) > max {
                    continue;
                }
                let text = match buffers.get(p.as_str()) {
                    Some(t) => Some(t.to_string()),
                    None if oculus::database_file::is_left_alone(e.path()) => None,
                    None => std::fs::read(e.path()).ok().and_then(|b| String::from_utf8(b).ok()),
                };
                if text.is_some_and(|t| oculus::recipe::touches(&t, steps)) {
                    out.push(p);
                }
            }
            Ok((out, Some(dir)))
        }
    }
}

/// Work out a recipe for its scope's files (or just `only`).
fn work_out_recipe(args: &RecipeArgs, only: Option<&str>, state: &AppState) -> Result<(Vec<Worked>, Option<String>), String> {
    let steps = oculus::recipe::compile(&args.steps).map_err(|e| e.to_string())?;
    let buffers: std::collections::HashMap<&str, &str> =
        args.buffers.iter().map(|d| (d.path.as_str(), d.text.as_str())).collect();
    let (paths, folder) = recipe_candidates(args, &steps, &buffers, state)?;
    let mut out = Vec::new();
    let mut needs_approval = false;
    for path in paths {
        if only.is_some_and(|p| p != path) {
            continue;
        }
        let mut w = Worked {
            outcome: FileOutcome { path: path.clone(), outcome: "skip", count: 0, reason: None, text: None },
            before: String::new(),
            after: String::new(),
            disk: None,
        };
        let (text, disk) = match buffers.get(path.as_str()) {
            Some(t) => (t.to_string(), None),
            None => match read_for_replace(&path, state) {
                Ok((_, p, _)) if !replace_allowed(&p, state) => {
                    w.outcome.reason = Some(NOT_ALLOWED.into());
                    needs_approval = true;
                    out.push(w);
                    continue;
                }
                Ok((t, p, m)) => (t, Some((p, m))),
                Err(reason) => {
                    w.outcome.reason = Some(reason);
                    out.push(w);
                    continue;
                }
            },
        };
        let (after, counts) = oculus::recipe::apply(&text, &steps);
        let n: usize = counts.iter().sum();
        if n == 0 {
            continue; // the index's copy matched, the file no longer does
        }
        w.outcome.outcome = if disk.is_some() { "write" } else { "buffer" };
        w.outcome.count = n;
        w.before = text;
        w.after = after;
        w.disk = disk;
        out.push(w);
    }
    let approval = if needs_approval { folder.map(|f| f.to_string_lossy().into_owned()) } else { None };
    Ok((out, approval))
}

fn recipe_result(worked: Vec<Worked>, journal: Option<String>, approval: Option<String>) -> ReplaceResult {
    let replaced = worked.iter().filter(|w| matches!(w.outcome.outcome, "write" | "buffer")).map(|w| w.outcome.count).sum();
    ReplaceResult { files: worked.into_iter().map(|w| w.outcome).collect(), replaced, journal, approval }
}

/// What a recipe would change, file by file — nothing is changed.
#[tauri::command]
pub async fn recipe_plan(args: RecipeArgs, app: AppHandle) -> Result<ReplaceResult, String> {
    blocking(move || {
        let (worked, approval) = work_out_recipe(&args, None, &app.state::<AppState>())?;
        Ok(recipe_result(worked, None, approval))
    })
    .await
}

/// One file before and after a recipe, for the compare view.
#[tauri::command]
pub async fn recipe_preview_file(args: RecipeArgs, path: String, app: AppHandle) -> Result<FilePreview, String> {
    blocking(move || {
        let (mut worked, _) = work_out_recipe(&args, Some(&path), &app.state::<AppState>())?;
        let w = worked.pop().ok_or("The recipe changes nothing in that file")?;
        Ok(FilePreview { before: w.before, after: w.after, reason: w.outcome.reason })
    })
    .await
}

/// Run a recipe: each file read once, every step applied in order, written
/// once (journal, Undo, Replace History as for Replace All).
#[tauri::command]
pub async fn recipe_apply(args: RecipeArgs, window: WebviewWindow, app: AppHandle) -> Result<ReplaceResult, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let (mut worked, approval) = work_out_recipe(&args, None, &state)?;
        let steps = args.steps.len();
        let label = format!("{steps} step{}", if steps == 1 { "" } else { "s" });
        let id = commit_worked(&mut worked, &window, &format!("Recipe “{}”", args.name), &label)?;
        Ok(recipe_result(worked, id, approval))
    })
    .await
}

// ── Rename symbol ────────────────────────────────────────────────────────────

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePrepared {
    /// A finished Find All holding the places to rename: plan and apply it with
    /// `replace_plan` / `replace_apply` (replacement = the new name).
    job: u64,
    files: usize,
    total: usize,
}

/// Get ready to rename `name`: where it occurs as code (Find All References,
/// from the open document's own text), as a finished Find All job, so Replace
/// All's plan, checks, journal and undo all apply. Each file is checked again
/// when replaced: a name in a comment or a string is never touched.
#[tauri::command]
pub async fn rename_prepare(name: String, path: String, text: String, window: WebviewWindow) -> Result<RenamePrepared, String> {
    let label = window.label().to_string();
    blocking(move || {
        let refs = with_read_conn(|conn| {
            let live = symbols::Live { path: &path, text: &text };
            symbols::find_references(conn, &name, &path, Some(live), &|| false).map_err(|e| e.to_string())
        })?;
        if refs.truncated {
            return Err(format!(
                "“{name}” occurs in too many places to rename at once: use Find in the sidebar, with match case, whole word and Code"
            ));
        }
        if refs.total == 0 {
            return Err(format!("“{name}” isn't used as code here"));
        }
        let files: Vec<find::FileHits> = refs
            .files
            .into_iter()
            .map(|f| {
                let hits: Vec<find::Hit> = f
                    .occurrences
                    .iter()
                    .map(|o| find::Hit {
                        line: o.line,
                        col: o.col,
                        len: o.len,
                        text: o.line_text.clone(),
                        mark: [o.text_col, o.text_col + o.len],
                        cut: o.line_text.starts_with('…'),
                        before: Vec::new(),
                        after: Vec::new(),
                    })
                    .collect();
                let source = if f.path == path { find::FileSource::Open } else { find::FileSource::Index };
                find::FileHits { path: f.path, source, total: hits.len(), hits, partial: None }
            })
            .collect();
        let request = find::FindRequest {
            query: name,
            options: search::SearchOptions { match_case: true, whole_word: true, regex: false },
            syntax: oculus::syntax_scope::SyntaxScope::Code,
            ..Default::default()
        };
        let stats = find::FindStats {
            files_searched: files.len(),
            files_matched: files.len(),
            hits: refs.total,
            ..Default::default()
        };
        let id = NEXT_FIND.fetch_add(1, Ordering::SeqCst);
        let prepared = RenamePrepared { job: id, files: files.len(), total: refs.total };
        let mut jobs = FIND_JOBS.lock().unwrap();
        jobs.push(FindJob {
            id,
            window: label,
            cancel: Arc::new(AtomicBool::new(false)),
            request,
            roots: Vec::new(),
            files,
            stats: Some(stats),
            folder: None,
        });
        let excess = jobs.len().saturating_sub(KEEP_FIND_JOBS);
        jobs.drain(..excess);
        Ok(prepared)
    })
    .await
}

// ── Code symbols (see oculus::symbols) ───────────────────────────────────────

/// A document's outline, from its text as it is now, unsaved edits included.
/// The path only tells the language.
#[tauri::command]
pub async fn file_symbols(path: String, text: String) -> Result<Vec<symbols::Symbol>, String> {
    blocking(move || {
        Ok(symbols::Lang::detect(&path, &text).map(|lang| symbols::symbols(lang, &text)).unwrap_or_default())
    })
    .await
}

/// Where `name` is defined, for go to definition from `path`, whose unsaved
/// `text` (if given) is used in place of what the index holds for it.
#[tauri::command]
pub async fn find_definitions(
    name: String,
    path: String,
    text: Option<String>,
) -> Result<Vec<symbols::Definition>, String> {
    blocking(move || {
        with_read_conn(|conn| {
            let live = text.as_deref().map(|text| symbols::Live { path: &path, text });
            symbols::find_definitions(conn, &name, &path, live).map_err(|e| e.to_string())
        })
    })
    .await
}

/// Whether files like `path` are indexed (by its extension, or as extensionless):
/// if not, definitions and references come only from the open document.
#[tauri::command]
pub fn is_indexed_type(path: String, state: State<AppState>) -> bool {
    let cfg = state.app_cfg.lock().unwrap().to_index_config();
    file_utils::is_eligible(Path::new(&path), &cfg)
}

/// Generation of the latest `find_references`: an older one still running stops.
static REFERENCES: search::SearchGeneration = search::SearchGeneration::new();

/// Where `name` occurs as code, in the indexed files of `path`'s language family.
#[tauri::command]
pub async fn find_references(
    name: String,
    path: String,
    text: Option<String>,
) -> Result<symbols::References, String> {
    let mine = REFERENCES.next();
    blocking(move || {
        with_read_conn(|conn| {
            let live = text.as_deref().map(|text| symbols::Live { path: &path, text });
            symbols::find_references(conn, &name, &path, live, &|| REFERENCES.current() != mine)
                .map_err(|e| e.to_string())
        })
    })
    .await
}

/// Definitions whose name contains `query`, across the index (⌘T).
#[tauri::command]
pub async fn workspace_symbols(query: String) -> Result<Vec<symbols::Definition>, String> {
    blocking(move || with_read_conn(|conn| symbols::workspace_symbols(conn, &query, 200).map_err(|e| e.to_string())))
        .await
}

// ── Paths in stack traces (see oculus::locate) ───────────────────────────────

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathCandidate {
    path: String,
    /// In an indexed or granted folder: it opens without asking.
    inside: bool,
}

/// The files a path in a trace may mean, best first. `from` is the document
/// it was found in.
#[tauri::command]
pub async fn resolve_path_hint(
    hint: String,
    from: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<PathCandidate>, String> {
    let found = blocking(move || {
        with_read_conn(|conn| locate::resolve_hint(conn, &hint, from.as_deref()).map_err(|e| e.to_string()))
    })
    .await?;
    Ok(found
        .into_iter()
        .map(|path| PathCandidate { inside: state.policy.check_read(&path).is_ok(), path })
        .collect())
}

/// A trace names a file outside the folders the app may read: open it only if
/// the user says so, in a native dialog — the page can't answer it for them.
#[tauri::command]
pub async fn confirm_outside_file(path: String, window: WebviewWindow, state: State<'_, AppState>) -> Result<bool, String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let file = Path::new(&path).canonicalize().map_err(|e| format!("{path}: {e}"))?;
    if !file.is_file() {
        return Err(format!("Not a regular file: {path}"));
    }
    if state.policy.check_read(&path).is_ok() {
        return Ok(true);
    }
    let shown = file.display().to_string();
    let dialog = window
        .dialog()
        .message(format!(
            "{shown}\n\nThis file is outside your indexed folders. Kairo opens files there only when you allow it."
        ))
        .title("Open a file outside your folders?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Open".into(), "Cancel".into()))
        .parent(&window);
    let allowed = tauri::async_runtime::spawn_blocking(move || dialog.blocking_show())
        .await
        .map_err(|e| e.to_string())?;
    if allowed {
        grant_path(&state, &file);
    }
    Ok(allowed)
}

/// Largest document the editor loads (the UI's notice names it). Anything
/// bigger opens read-only, showing only its start.
pub const MAX_READ_BYTES: u64 = 8 * 1024 * 1024;

fn mtime_ms(meta: &std::fs::Metadata) -> Option<i64> {
    let d = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(d.as_millis()).ok()
}

/// Decode file bytes as UTF-8, reporting whether anything had to be replaced.
/// A read cut off by the size cap may end mid-character; that partial
/// character is dropped rather than flagging the whole file as undecodable.
fn decode_text(buf: Vec<u8>, truncated: bool) -> (String, bool) {
    match String::from_utf8(buf) {
        Ok(s) => (s, false),
        Err(e) => {
            let err = e.utf8_error();
            if truncated && err.error_len().is_none() {
                let valid = err.valid_up_to();
                let mut bytes = e.into_bytes();
                bytes.truncate(valid);
                (String::from_utf8(bytes).unwrap_or_default(), false)
            } else {
                (String::from_utf8_lossy(e.as_bytes()).into_owned(), true)
            }
        }
    }
}

/// `limit`: read no more than this many bytes, to tell what a file is from its start.
#[tauri::command]
pub async fn read_file_content(path: String, limit: Option<u64>, app: AppHandle) -> Result<FileContentDto, String> {
    disk::read(move || read_document(&path, limit, &app.state::<AppState>())).await
}

fn read_document(path: &str, limit: Option<u64>, state: &AppState) -> Result<FileContentDto, String> {
    use std::io::Read;
    let p = state.policy.check_contents(path)?;
    let file = std::fs::File::open(&p).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    let cap = limit.unwrap_or(MAX_READ_BYTES).min(MAX_READ_BYTES);
    // One byte past the cap tells a file of exactly the cap from a longer one,
    // even if it grew since the metadata was read.
    let mut buf = Vec::with_capacity(meta.len().min(cap) as usize + 1);
    file.take(cap + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let truncated = buf.len() as u64 > cap;
    buf.truncate(cap as usize);
    let (text, lossy) = decode_text(buf, truncated);
    let read_only = state.policy.read_only(&p);
    Ok(FileContentDto { text, truncated, lossy, size: meta.len(), mtime: mtime_ms(&meta), read_only })
}

/// What `follow_read` found (OCU-32: Follow a growing file, like `tail -f`).
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct FollowReadDto {
    /// The text read: what was appended since `from`, or (`reset`, or no `from`) the file from
    /// `start`.
    pub text: String,
    /// Where `text` begins in the file (bytes). More than 0 only when the file is larger than
    /// `MAX_READ_BYTES` and only its end is shown (from the start of a line).
    pub start: u64,
    /// Where the next read starts (bytes): the end of what was decoded. A character cut in half
    /// by the writer waits for the next read.
    pub next: u64,
    /// The file's size and modification time when read.
    pub size: u64,
    pub mtime: Option<i64>,
    /// The file's identity (its inode), so a file replaced under the same name (a rotated log)
    /// is noticed even when it is already as long as the old one.
    pub id: Option<u64>,
    /// The text replaces the document instead of extending it: the first read, or the file was
    /// cut (shorter than `from`) or replaced (another id).
    pub reset: bool,
    /// More was appended than one read takes (`MAX_FOLLOW_BYTES`): read again at once.
    pub more: bool,
    /// Undecodable bytes became U+FFFD.
    pub lossy: bool,
    /// The lines of the file before `start` (a reset only; 0 otherwise), so the text shown is
    /// numbered from the file's first line: its first line is line `lines_before + 1` (OCU-40).
    pub lines_before: u64,
}

/// How many lines end in the file's first `end` bytes: counted once per reset of a followed
/// file whose end alone is shown, in blocks, so a large log never sits in memory whole.
fn count_lines_before(file: &mut std::fs::File, end: u64) -> Result<u64, String> {
    use std::io::{Read, Seek, SeekFrom};
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut left = end;
    let mut lines = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    while left > 0 {
        let want = left.min(buf.len() as u64) as usize;
        let n = file.read(&mut buf[..want]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        lines += buf[..n].iter().filter(|&&b| b == b'\n').count() as u64;
        left -= n as u64;
    }
    Ok(lines)
}

/// The most one follow read appends.
pub const MAX_FOLLOW_BYTES: u64 = 4 * 1024 * 1024;

#[cfg(unix)]
fn file_id(meta: &std::fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(meta.ino())
}

#[cfg(not(unix))]
fn file_id(_meta: &std::fs::Metadata) -> Option<u64> {
    None
}

/// Decode what a follow read got: a character cut at the end waits for the next read (the
/// returned count is the bytes used); other undecodable bytes become U+FFFD.
fn decode_appended(buf: Vec<u8>) -> (String, u64, bool) {
    match String::from_utf8(buf) {
        Ok(s) => {
            let n = s.len() as u64;
            (s, n, false)
        }
        Err(e) => {
            let err = e.utf8_error();
            if err.error_len().is_none() {
                let valid = err.valid_up_to();
                let mut bytes = e.into_bytes();
                bytes.truncate(valid);
                match String::from_utf8(bytes) {
                    Ok(s) => (s, valid as u64, false),
                    Err(e) => {
                        let s = String::from_utf8_lossy(e.as_bytes()).into_owned();
                        (s, valid as u64, true)
                    }
                }
            } else {
                let n = e.as_bytes().len() as u64;
                (String::from_utf8_lossy(e.as_bytes()).into_owned(), n, true)
            }
        }
    }
}

/// Read a growing file for Follow (OCU-32), reading only what was appended:
/// - no `from`: the file to show, whole, or its last `MAX_READ_BYTES` from the start of a line;
/// - `from`: the bytes appended since (at most `MAX_FOLLOW_BYTES`), or, when the file was cut
///   or replaced (`id`), the file to show again, as without `from`.
pub fn follow_read_at(path: &Path, from: Option<u64>, id: Option<u64>) -> Result<FollowReadDto, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    let size = meta.len();
    let now_id = file_id(&meta);
    let replaced = matches!((id, now_id), (Some(a), Some(b)) if a != b);
    let appended_from = match from {
        Some(f) if f <= size && !replaced => Some(f),
        _ => None,
    };
    let (start, cap) = match appended_from {
        Some(f) => (f, MAX_FOLLOW_BYTES),
        None => (size.saturating_sub(MAX_READ_BYTES), MAX_READ_BYTES),
    };
    file.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
    let mut buf = Vec::with_capacity(size.saturating_sub(start).min(cap) as usize);
    (&mut file).take(cap).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let mut start = start;
    if appended_from.is_none() && start > 0 {
        // Only the end fits: begin at a line, so the first line shown is whole.
        if let Some(nl) = buf.iter().position(|&b| b == b'\n') {
            buf.drain(..=nl);
            start += nl as u64 + 1;
        }
    }
    let read = buf.len() as u64;
    let (text, used, lossy) = decode_appended(buf);
    let lines_before = if appended_from.is_none() && start > 0 { count_lines_before(&mut file, start)? } else { 0 };
    Ok(FollowReadDto {
        text,
        start,
        next: start + used,
        size,
        mtime: mtime_ms(&meta),
        id: now_id,
        reset: appended_from.is_none(),
        more: appended_from.is_some() && read == cap,
        lossy,
        lines_before,
    })
}

/// Off the main thread: a reset of a large file counts its lines before the part shown.
#[tauri::command]
pub async fn follow_read(path: String, from: Option<u64>, id: Option<u64>, state: State<'_, AppState>) -> Result<FollowReadDto, String> {
    let p = state.policy.check_contents(&path)?;
    blocking(move || follow_read_at(&p, from, id)).await
}

#[cfg(test)]
mod follow_tests {
    use super::*;
    use std::io::Write;

    fn append(p: &Path, s: &[u8]) {
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(p).unwrap();
        f.write_all(s).unwrap();
    }

    #[test]
    fn reads_the_whole_file_first_then_only_what_was_appended() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("app.log");
        append(&p, b"one\ntwo\n");
        let first = follow_read_at(&p, None, None).unwrap();
        assert_eq!(first.text, "one\ntwo\n");
        assert!(first.reset);
        assert_eq!((first.start, first.next, first.size), (0, 8, 8));

        let none = follow_read_at(&p, Some(first.next), first.id).unwrap();
        assert_eq!(none.text, "");
        assert!(!none.reset && !none.more);
        assert_eq!(none.next, 8);

        append(&p, b"three\n");
        let more = follow_read_at(&p, Some(first.next), first.id).unwrap();
        assert_eq!(more.text, "three\n");
        assert!(!more.reset);
        assert_eq!((more.start, more.next, more.size), (8, 14, 14));
    }

    #[test]
    fn a_character_cut_in_half_waits_for_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("app.log");
        append(&p, b"a\n");
        let first = follow_read_at(&p, None, None).unwrap();
        // "é" is C3 A9: the writer has written only its first byte so far.
        append(&p, b"caf\xC3");
        let half = follow_read_at(&p, Some(first.next), first.id).unwrap();
        assert_eq!(half.text, "caf");
        assert!(!half.lossy);
        assert_eq!(half.next, 5);
        append(&p, b"\xA9\n");
        let rest = follow_read_at(&p, Some(half.next), half.id).unwrap();
        assert_eq!(rest.text, "é\n");
    }

    #[test]
    fn a_file_cut_shorter_starts_again() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("app.log");
        append(&p, b"old line one\nold line two\n");
        let first = follow_read_at(&p, None, None).unwrap();
        std::fs::write(&p, b"new\n").unwrap();
        let again = follow_read_at(&p, Some(first.next), first.id).unwrap();
        assert!(again.reset);
        assert_eq!(again.text, "new\n");
        assert_eq!(again.next, 4);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_replaced_under_its_name_starts_again_even_when_longer() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("app.log");
        append(&p, b"a\n");
        let first = follow_read_at(&p, None, None).unwrap();
        // Rotation: the old file moves away, a new one takes the name and is already longer.
        std::fs::rename(&p, tmp.path().join("app.log.1")).unwrap();
        append(&p, b"rotated and longer\n");
        let again = follow_read_at(&p, Some(first.next), first.id).unwrap();
        assert!(again.reset);
        assert_eq!(again.text, "rotated and longer\n");
    }

    #[test]
    fn a_large_file_shows_its_end_from_a_whole_line() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("big.log");
        let line = b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde\n"; // 64 bytes
        let n = (MAX_READ_BYTES / 64) as usize + 10;
        let mut f = std::fs::File::create(&p).unwrap();
        for _ in 0..n {
            f.write_all(line).unwrap();
        }
        f.write_all(b"last\n").unwrap();
        drop(f);
        let size = std::fs::metadata(&p).unwrap().len();
        let r = follow_read_at(&p, None, None).unwrap();
        assert!(r.start > 0);
        assert_eq!(r.start % 64, 0, "the text begins at a line");
        assert!(r.text.ends_with("last\n"));
        assert_eq!(r.next, size);
        assert!(r.text.len() as u64 <= MAX_READ_BYTES);
        // Numbered from the file's first line (OCU-40): every line before is 64 bytes.
        assert_eq!(r.lines_before, r.start / 64);
        let shown = r.text.matches('\n').count() as u64;
        assert_eq!(r.lines_before + shown, n as u64 + 1, "every line of the file, once");
        // What is appended after is not a reset: nothing to count.
        append(&p, b"more\n");
        let more = follow_read_at(&p, Some(r.next), r.id).unwrap();
        assert_eq!((more.text.as_str(), more.lines_before), ("more\n", 0));
    }

    #[test]
    fn a_small_file_has_no_lines_before() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("small.log");
        append(&p, b"one\ntwo\n");
        assert_eq!(follow_read_at(&p, None, None).unwrap().lines_before, 0);
    }

    #[test]
    fn a_long_append_comes_in_reads_of_at_most_the_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("burst.log");
        append(&p, b"x\n");
        let first = follow_read_at(&p, None, None).unwrap();
        append(&p, &vec![b'y'; (MAX_FOLLOW_BYTES + 100) as usize]);
        let a = follow_read_at(&p, Some(first.next), first.id).unwrap();
        assert!(a.more);
        assert_eq!(a.text.len() as u64, MAX_FOLLOW_BYTES);
        let b = follow_read_at(&p, Some(a.next), a.id).unwrap();
        assert!(!b.more);
        assert_eq!(b.text.len(), 100);
    }
}

/// An Excel file as the table opens it (OCU-67): its sheets; `read_sheet` reads one.
#[derive(serde::Serialize)]
pub struct WorkbookDto {
    pub sheets: Vec<oculus::workbook::SheetInfo>,
    pub size: u64,
    pub mtime: Option<i64>,
}

#[tauri::command]
pub async fn open_workbook(path: String, state: State<'_, AppState>) -> Result<WorkbookDto, String> {
    let p = state.policy.check_contents(&path)?;
    blocking(move || {
        // Before the content: a write in between shows as a change at the next check.
        let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
        let sheets = oculus::workbook::sheets(&p).map_err(|e| e.to_string())?;
        Ok(WorkbookDto { sheets, size: meta.len(), mtime: mtime_ms(&meta) })
    })
    .await
}

#[tauri::command]
pub async fn read_sheet(path: String, sheet: String, state: State<'_, AppState>) -> Result<oculus::workbook::Sheet, String> {
    let p = state.policy.check_contents(&path)?;
    blocking(move || oculus::workbook::read_sheet(&p, &sheet).map_err(|e| e.to_string())).await
}

/// Where a search hit's line is in an Excel file: the sheet, and the row's number in it.
#[tauri::command]
pub async fn workbook_place(path: String, line: u32, state: State<'_, AppState>) -> Result<Option<(String, Option<u32>)>, String> {
    let p = state.policy.check_contents(&path)?;
    blocking(move || oculus::workbook::place(&p, line).map_err(|e| e.to_string())).await
}

/// Current modification times (ms) of the given files, None where one is gone
/// or out of reach. The UI polls this for its open documents to notice edits
/// made outside the app.
#[tauri::command]
pub async fn file_mtimes(paths: Vec<String>, app: AppHandle) -> Result<Vec<Option<i64>>, String> {
    disk::read(move || {
        let state = app.state::<AppState>();
        Ok(paths
            .iter()
            .map(|p| {
                let canon = state.policy.check_read(p).ok()?;
                mtime_ms(&std::fs::metadata(canon).ok()?)
            })
            .collect())
    })
    .await
}

/// Largest image a rendered document may show.
pub const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

/// Extensions a rendered document may load as images.
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "ico", "svg"];

/// The bytes of an image a rendered document refers to (markdown images, Marp
/// slide backgrounds). The webview shows them through blob: URLs, which the CSP
/// allows, rather than opening the asset protocol to the filesystem. Only image
/// files the path policy already lets the webview read.
#[tauri::command]
pub async fn read_image(path: String, app: AppHandle) -> Result<tauri::ipc::Response, String> {
    disk::read(move || image_bytes(&path, &app.state::<AppState>())).await.map(tauri::ipc::Response::new)
}

fn image_bytes(path: &str, state: &AppState) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let p = state.policy.check_contents(path)?;
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !IMAGE_EXTS.contains(&ext.as_str()) {
        return Err(format!("Not an image: {path}"));
    }
    let file = std::fs::File::open(&p).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    file.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() as u64 > MAX_IMAGE_BYTES {
        return Err(format!("Image larger than {} MB: {path}", MAX_IMAGE_BYTES / (1024 * 1024)));
    }
    Ok(buf)
}

/// Name of the recovery copy for `path`: a hash of the full path (so two files
/// with one name can't collide) plus the file name (so a person can find it).
fn recovery_name(path: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{:016x}-{name}", h.finish())
}

/// Write `text` over `path` in place and return the new modification time.
///
/// In place rather than write-to-temp-and-rename: a rename swaps in a new
/// inode, which drops the file's Finder tags and other extended attributes,
/// its creation date and any hard links, and fails in a folder you can't write
/// to even when the file itself is writable. Crash safety comes instead from a
/// copy of the new text kept in the recovery folder until the write is on disk.
fn write_text(path: &Path, text: &str) -> std::io::Result<Option<i64>> {
    let recovery = config::recovery_dir().ok().map(|d| d.join(recovery_name(path)));
    if let Some(r) = &recovery {
        let _ = std::fs::write(r, text);
    }
    let mtime = write_bytes(path, text.as_bytes())?;
    if let Some(r) = &recovery {
        let _ = std::fs::remove_file(r);
    }
    Ok(mtime)
}

/// Write `bytes` over `path` in place (see write_text, which adds the recovery
/// copy) and return the new modification time.
fn write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<Option<i64>> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    // The path was checked as a regular file or a new name; never follow a
    // symlink swapped in since (the check and this open are separate steps).
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut opts, libc::O_NOFOLLOW);
    let mut f = opts.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(f.metadata().ok().and_then(|m| mtime_ms(&m)))
}

fn emit_saved(window: &WebviewWindow, path: &str, mtime: Option<i64>) {
    let _ = window.app_handle().emit(
        "file_saved",
        FileSavedEvent { path: path.to_string(), mtime, window: window.label().to_string() },
    );
}

/// Save a document. With `expected_mtime` (the mtime it was loaded or last
/// saved with), refuses with `Conflict` if the file changed on disk since.
#[tauri::command]
pub async fn save_file_content(
    path: String,
    content: String,
    expected_mtime: Option<i64>,
    window: WebviewWindow,
) -> Result<SavedDto, SaveError> {
    disk::SAVES
        .write(move || {
            let mtime = save_document(&path, &content, expected_mtime, &window.state::<AppState>())?;
            emit_saved(&window, &path, mtime);
            Ok(SavedDto { path, mtime })
        })
        .await
}

/// The check for a change on disk and the write are one step: saves run one at a time.
fn save_document(path: &str, content: &str, expected_mtime: Option<i64>, state: &AppState) -> Result<Option<i64>, SaveError> {
    let p = state.policy.check_write(path)?;
    if oculus::workbook::is_workbook(&p) {
        return Err(EXCEL_READ_ONLY.to_string().into());
    }
    if let Some(expected) = expected_mtime {
        if let Ok(meta) = std::fs::metadata(&p) {
            let disk = mtime_ms(&meta);
            if disk != Some(expected) {
                return Err(SaveError::Conflict { disk_mtime: disk });
            }
        }
    }
    Ok(write_text(&p, content).map_err(|e| e.to_string())?)
}

/// Ask where to save `content` with the native dialog, then write it there.
/// Returns None when the dialog is cancelled. The dialog runs here rather than
/// in the webview so the chosen path never round-trips through the page as an
/// unchecked argument.
#[tauri::command]
pub async fn save_file_as(
    default_path: String,
    content: String,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<SavedDto>, String> {
    let Some(chosen) = ask_save_path(&window, &default_path)? else { return Ok(None) };
    let to = chosen.clone();
    let mtime = disk::SAVES.write(move || write_text(&to, &content).map_err(|e| e.to_string())).await?;
    Ok(Some(saved_as(&window, &state, &chosen, mtime)))
}

/// Like save_file_as, for binary content (a diagram exported as PNG). The
/// bytes are the raw request body rather than a JSON array of numbers; the
/// suggested path comes percent-encoded in the `x-default-path` header, as a
/// header value must be ASCII.
#[tauri::command]
pub async fn save_bytes_as(
    request: tauri::ipc::Request<'_>,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<SavedDto>, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("save_bytes_as expects the file's bytes as the request body".into());
    };
    let default_path = request
        .headers()
        .get("x-default-path")
        .and_then(|v| v.to_str().ok())
        .map(|v| percent_encoding::percent_decode_str(v).decode_utf8_lossy().into_owned())
        .unwrap_or_default();
    let Some(chosen) = ask_save_path(&window, &default_path)? else { return Ok(None) };
    let (to, bytes) = (chosen.clone(), bytes.clone());
    let mtime = disk::SAVES.write(move || write_bytes(&to, &bytes).map_err(|e| e.to_string())).await?;
    Ok(Some(saved_as(&window, &state, &chosen, mtime)))
}

/// The native save dialog, opened at `default_path`'s folder with its name
/// filled in. None when cancelled.
fn ask_save_path(window: &WebviewWindow, default_path: &str) -> Result<Option<std::path::PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    let default = Path::new(default_path);
    let mut dialog = window.dialog().file().set_parent(window);
    if let Some(dir) = default.parent().filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    if let Some(name) = default.file_name() {
        dialog = dialog.set_file_name(name.to_string_lossy());
    }
    let Some(chosen) = dialog.blocking_save_file() else { return Ok(None) };
    chosen.into_path().map(Some).map_err(|e| e.to_string())
}

/// After a Save As: the chosen file becomes usable by the app, and windows hear of it.
fn saved_as(window: &WebviewWindow, state: &AppState, chosen: &Path, mtime: Option<i64>) -> SavedDto {
    grant_path(state, chosen);
    let path = chosen.to_string_lossy().into_owned();
    emit_saved(window, &path, mtime);
    SavedDto { path, mtime }
}

/// Let the user pick a folder with the native dialog; the folder is granted to
/// the webviews (for creating documents in it, or indexing it).
#[tauri::command]
pub async fn pick_directory(
    title: Option<String>,
    default_path: Option<String>,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialog = window.dialog().file().set_parent(&window);
    if let Some(t) = title {
        dialog = dialog.set_title(t);
    }
    if let Some(dir) = default_path.as_deref().map(Path::new).filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    let Some(chosen) = dialog.blocking_pick_folder() else { return Ok(None) };
    let chosen = chosen
        .into_path()
        .map_err(|e| e.to_string())?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    grant_path(&state, &chosen);
    Ok(Some(chosen.to_string_lossy().into_owned()))
}

/// Let the user pick an image for a document (Add Markdown › Image…, OCU-27): the native dialog,
/// image files only. The file is granted to the webviews, so the preview can show it.
#[tauri::command]
pub async fn pick_image(
    default_path: Option<String>,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose an Image")
        .add_filter("Images", IMAGE_EXTS);
    if let Some(dir) = default_path.as_deref().map(Path::new).filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    let Some(chosen) = dialog.blocking_pick_file() else { return Ok(None) };
    let chosen = chosen
        .into_path()
        .map_err(|e| e.to_string())?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    grant_path(&state, &chosen);
    Ok(Some(chosen.to_string_lossy().into_owned()))
}

/// One-time import of paths the UI already had open before access was checked:
/// tabs restored from an earlier version and the new-document folder. Accepted
/// only once; afterwards access comes from dialogs, drops and indexed folders.
#[tauri::command]
pub fn import_legacy_grants(paths: Vec<String>, state: State<AppState>) -> Result<(), String> {
    if state.app_cfg.lock().unwrap().legacy_grants_imported {
        return Ok(());
    }
    // Never hand out a whole home folder or anything above it this way.
    let home = dirs_home();
    for raw in &paths {
        let p = Path::new(raw);
        let Ok(canon) = p.canonicalize() else { continue };
        if state.policy.covers(&canon) {
            continue; // already inside an indexed folder
        }
        if canon.is_dir() && home.as_ref().is_some_and(|h| h.starts_with(&canon)) {
            continue;
        }
        state.policy.grant(&canon);
    }
    let granted = state.policy.granted_paths();
    state
        .change_config(|cfg| {
            cfg.granted_paths = granted;
            cfg.legacy_grants_imported = true;
        })
        .map(|_| ())
}

fn dirs_home() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(std::path::PathBuf::from).and_then(|h| h.canonicalize().ok())
}

/// Show a file in Finder, selected.
#[tauri::command]
pub fn reveal_in_finder(path: String, app: AppHandle, state: State<AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = state.policy.check_read(&path)?;
    app.opener().reveal_item_in_dir(p).map_err(|e| e.to_string())
}

/// Open a file in the app the system associates with it.
#[tauri::command]
pub fn open_with_default_app(path: String, app: AppHandle, state: State<AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = state.policy.check_read(&path)?;
    app.opener()
        .open_path(p.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Open a link from a rendered document in the default browser or mail app.
/// Anything other than http(s) and mailto is refused.
#[tauri::command]
pub fn open_external(url: String, app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let parsed = tauri::Url::parse(&url).map_err(|e| e.to_string())?;
    match parsed.scheme() {
        "http" | "https" | "mailto" => {}
        other => return Err(format!("Refusing to open a {other}: link")),
    }
    app.opener().open_url(parsed.as_str(), None::<&str>).map_err(|e| e.to_string())
}

/// Render Unix permissions the way `ls -l` does, e.g. `-rw-r--r-- (644)`,
/// plus the owning uid/gid. Falls back to a plain read-only flag off Unix.
#[cfg(unix)]
fn format_permissions(meta: &std::fs::Metadata) -> (String, Option<String>) {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let mode = meta.permissions().mode();
    let bit = |m: u32, c: char| if mode & m != 0 { c } else { '-' };
    // The execute slot doubles as the setuid/setgid/sticky indicator.
    let exec = |x: u32, special: u32, lower: char, upper: char| match (mode & x != 0, mode & special != 0) {
        (true, true) => lower,
        (false, true) => upper,
        (true, false) => 'x',
        (false, false) => '-',
    };

    let mut s = String::with_capacity(10);
    s.push(if meta.is_dir() { 'd' } else if meta.file_type().is_symlink() { 'l' } else { '-' });
    s.push(bit(0o400, 'r'));
    s.push(bit(0o200, 'w'));
    s.push(exec(0o100, 0o4000, 's', 'S'));
    s.push(bit(0o040, 'r'));
    s.push(bit(0o020, 'w'));
    s.push(exec(0o010, 0o2000, 's', 'S'));
    s.push(bit(0o004, 'r'));
    s.push(bit(0o002, 'w'));
    s.push(exec(0o001, 0o1000, 't', 'T'));

    (
        format!("{} ({:o})", s, mode & 0o7777),
        Some(format!("uid {} · gid {}", meta.uid(), meta.gid())),
    )
}

#[cfg(not(unix))]
fn format_permissions(meta: &std::fs::Metadata) -> (String, Option<String>) {
    let s = if meta.permissions().readonly() { "read-only" } else { "read-write" };
    (s.to_string(), None)
}

/// Collect metadata for the document info drawer.
#[tauri::command]
pub async fn get_file_info(path: String, state: State<'_, AppState>) -> Result<FileInfoDto, String> {
    let p = state.policy.check_read(&path)?;
    blocking(move || file_info(path, p)).await
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn file_info(path: String, p: std::path::PathBuf) -> Result<FileInfoDto, String> {
    use md5::Md5;
    use sha2::{Digest, Sha256};
    use std::io::Read;

    /// Above this, hashing costs more than the drawer is worth — report None.
    const MAX_HASH_BYTES: u64 = 256 * 1024 * 1024;
    /// Above this, skip the line/word/char scan.
    const MAX_STATS_BYTES: u64 = 8 * 1024 * 1024;

    let p = &p;
    let meta = std::fs::metadata(p).map_err(|e| e.to_string())?;
    let size = meta.len();

    let secs = |t: std::io::Result<std::time::SystemTime>| -> Option<i64> {
        t.ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
    };

    // A database is not opened for this: neither read for its digests nor counted as text.
    let database = oculus::database_file::is_left_alone(p);
    let is_binary = database || oculus::file_utils::is_binary(p);
    let (permissions, owner) = format_permissions(&meta);

    // The file is read once. A text file small enough for statistics is read
    // whole and both digests and the statistics come from that one buffer;
    // anything else is hashed as a stream. Reads are bounded by the size seen
    // above, so a file that keeps growing can't keep them going.
    let wants_stats = !is_binary && size <= MAX_STATS_BYTES;
    let mut whole: Option<Vec<u8>> = None;
    let (md5, sha256) = if size <= MAX_HASH_BYTES && !database {
        let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?.take(size);
        let mut md5h = Md5::new();
        let mut sha = Sha256::new();
        if wants_stats {
            let mut bytes = Vec::with_capacity(size as usize);
            f.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            md5h.update(&bytes);
            sha.update(&bytes);
            whole = Some(bytes);
        } else {
            let mut buf = vec![0u8; 65536];
            loop {
                let n = f.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 { break; }
                md5h.update(&buf[..n]);
                sha.update(&buf[..n]);
            }
        }
        (Some(hex(&md5h.finalize())), Some(hex(&sha.finalize())))
    } else {
        (None, None)
    };

    // Text statistics
    let (line_count, word_count, char_count, line_ending) =
        if let Some(bytes) = whole.as_deref() {
            let text = String::from_utf8_lossy(bytes);
            let crlf = text.matches("\r\n").count();
            let lf = text.matches('\n').count() - crlf;
            let cr = text.matches('\r').count() - crlf;
            let ending = match (crlf > 0, lf > 0, cr > 0) {
                (false, false, false) => "None",
                (true, false, false) => "CRLF",
                (false, true, false) => "LF",
                (false, false, true) => "CR",
                _ => "Mixed",
            };
            let lines = if text.is_empty() { 0 } else { text.lines().count() as u64 };
            (
                Some(lines),
                Some(text.split_whitespace().count() as u64),
                Some(text.chars().count() as u64),
                Some(ending.to_string()),
            )
        } else {
            (None, None, None, None)
        };

    let indexed = with_read_conn(|conn| {
        Ok(conn.query_row("SELECT 1 FROM files WHERE path = ?1", [&path], |_| Ok(())).is_ok())
    })
    .unwrap_or(false);

    Ok(FileInfoDto {
        name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        extension: p.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default(),
        size,
        created: secs(meta.created()),
        modified: secs(meta.modified()),
        accessed: secs(meta.accessed()),
        permissions,
        owner,
        is_binary,
        file_kind: oculus::file_utils::classify(p).as_str().to_string(),
        indexed,
        md5,
        sha256,
        line_count,
        word_count,
        char_count,
        line_ending,
        path,
    })
}

/// Diff two texts the UI already holds: a buffer against its saved version or
/// the clipboard, or two open documents including their unsaved edits.
#[tauri::command]
pub async fn diff_texts(a: String, b: String) -> Result<DiffResult, String> {
    diff_off_main_thread(a, b).await
}

async fn diff_off_main_thread(a: String, b: String) -> Result<DiffResult, String> {
    tauri::async_runtime::spawn_blocking(move || diff_strings(&a, &b))
        .await
        .map_err(|e| e.to_string())
}

fn diff_strings(a: &str, b: &str) -> DiffResult {
    use similar::{ChangeTag, DiffTag, TextDiff};

    // What the compare view shows; it says so when the diff goes on.
    const MAX_ROWS: usize = 3_000;
    // Longer texts leave out what is equal, but for these many lines around a change.
    const AROUND: usize = 20;

    let a_lines = a.lines().count();
    let b_lines = b.lines().count();

    // A deadline keeps a pathological pair (huge, nothing in common) from
    // spinning; past it the diff degrades to coarser hunks, still correct.
    let diff = TextDiff::configure()
        .timeout(std::time::Duration::from_secs(2))
        .diff_lines(a, b);
    let mut rows: Vec<DiffRow> = Vec::new();
    let (mut added, mut removed) = (0, 0);
    let long = a_lines.max(b_lines) > MAX_ROWS;
    let last = diff.ops().len().saturating_sub(1);

    let clean = |s: &str| s.trim_end_matches('\n').trim_end_matches('\r').to_string();

    for (at, op) in diff.ops().iter().enumerate() {
        if op.tag() == DiffTag::Equal {
            let len = op.old_range().len();
            // What is kept of it: after the change before it, and before the next.
            let head = if at == 0 { 0 } else { AROUND };
            let tail = if at == last { 0 } else { AROUND };
            let skip = if long && len > head + tail + 1 { head..len - tail } else { 0..0 };
            for (i, change) in diff.iter_changes(op).enumerate() {
                if rows.len() > MAX_ROWS { break; }
                if skip.contains(&i) {
                    if i == skip.start {
                        rows.push(DiffRow {
                            tag: "skip",
                            left_no: change.old_index().map(|i| (i + 1) as u32),
                            right_no: None,
                            left: Some(format!("{} equal lines", skip.len())),
                            right: None,
                        });
                    }
                    continue;
                }
                let text = clean(change.value());
                rows.push(DiffRow {
                    tag: "equal",
                    left_no: change.old_index().map(|i| (i + 1) as u32),
                    right_no: change.new_index().map(|i| (i + 1) as u32),
                    left: Some(text.clone()),
                    right: Some(text),
                });
            }
        } else {
            added += op.new_range().len();
            removed += op.old_range().len();
            if rows.len() > MAX_ROWS { continue; }
            // Collect deletions and insertions in this block, then pair them so
            // changed lines sit on the same row (extras become pure add/remove).
            let mut dels: Vec<(u32, String)> = Vec::new();
            let mut ins: Vec<(u32, String)> = Vec::new();
            for change in diff.iter_changes(op) {
                match change.tag() {
                    ChangeTag::Delete => {
                        if let Some(i) = change.old_index() {
                            dels.push(((i + 1) as u32, clean(change.value())));
                        }
                    }
                    ChangeTag::Insert => {
                        if let Some(i) = change.new_index() {
                            ins.push(((i + 1) as u32, clean(change.value())));
                        }
                    }
                    ChangeTag::Equal => {}
                }
            }
            let n = dels.len().max(ins.len());
            for i in 0..n {
                let row = match (dels.get(i), ins.get(i)) {
                    (Some((ln, lt)), Some((rn, rt))) => DiffRow {
                        tag: "replace",
                        left_no: Some(*ln), right_no: Some(*rn),
                        left: Some(lt.clone()), right: Some(rt.clone()),
                    },
                    (Some((ln, lt)), None) => DiffRow {
                        tag: "delete",
                        left_no: Some(*ln), right_no: None,
                        left: Some(lt.clone()), right: None,
                    },
                    (None, Some((rn, rt))) => DiffRow {
                        tag: "insert",
                        left_no: None, right_no: Some(*rn),
                        left: None, right: Some(rt.clone()),
                    },
                    (None, None) => continue,
                };
                rows.push(row);
                if rows.len() > MAX_ROWS { break; }
            }
        }
    }
    let truncated = rows.len() > MAX_ROWS;
    rows.truncate(MAX_ROWS);

    DiffResult { rows, truncated, added, removed, a_lines, b_lines }
}

// File operations from the tree. Done off the main thread (deleting a big
// folder or copying a big file takes a while); the index follows through the
// indexing worker, which reports the changes with `index_changed`. A renamed
// folder's files are re-keyed that way too: the old path is gone (its rows go)
// and the new one is walked.

#[tauri::command]
pub async fn rename_fs_item(
    old_path: String,
    new_path: String,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let old = state.policy.check_modify(&old_path)?;
    let new = state.policy.check_destination(&new_path)?;
    let (o, n) = (old.clone(), new.clone());
    let app = app_handle.clone();
    blocking(move || {
        std::fs::rename(&o, &n).map_err(|e| e.to_string())?;
        labels::follow(&app, |l| l.renamed(&o.to_string_lossy(), &n.to_string_lossy()));
        Ok(())
    })
    .await?;
    worker(&app_handle).submit(Job::Paths(vec![old, new]));
    Ok(())
}

#[tauri::command]
pub async fn copy_file(
    src_path: String,
    dst_path: String,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let src = state.policy.check_read(&src_path)?;
    let dst = state.policy.check_destination(&dst_path)?;
    let d = dst.clone();
    let app = app_handle.clone();
    blocking(move || {
        // Copied without what SQLite keeps beside it, a database in use would lack its last changes.
        oculus::database_file::while_free(&src, || copy_to_new(&src, &d).map_err(|e| e.to_string()))
            .unwrap_or_else(|| Err(format!("{} is open as a database: close its tab first", src.display())))?;
        labels::follow(&app, |l| l.copied(&src.to_string_lossy(), &d.to_string_lossy()));
        Ok(())
    })
    .await?;
    worker(&app_handle).submit(Job::Paths(vec![dst]));
    Ok(())
}

/// Copy `src` to a destination that must not exist yet. Unlike `fs::copy`,
/// never writes through a symlink at `dst` (one made after the policy check):
/// the destination is created exclusively and not followed.
fn copy_to_new(src: &Path, dst: &Path) -> std::io::Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut opts, libc::O_NOFOLLOW);
    let mut out = opts.open(dst)?;
    let mut input = std::fs::File::open(src)?;
    std::io::copy(&mut input, &mut out)?;
    if let Ok(meta) = input.metadata() {
        let _ = out.set_permissions(meta.permissions());
    }
    out.sync_all()
}

#[tauri::command]
pub async fn delete_fs_item(
    path: String,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let p = state.policy.check_modify(&path)?;
    let target = p.clone();
    let app = app_handle.clone();
    blocking(move || {
        // symlink_metadata: a link is removed as a link, never followed.
        let is_dir = std::fs::symlink_metadata(&target).map(|m| m.is_dir()).unwrap_or(false);
        if is_dir {
            std::fs::remove_dir_all(&target)
        } else {
            std::fs::remove_file(&target)
        }
        .map_err(|e| e.to_string())?;
        labels::follow(&app, |l| l.deleted(&target.to_string_lossy()));
        Ok(())
    })
    .await?;
    worker(&app_handle).submit(Job::Paths(vec![p]));
    Ok(())
}

#[tauri::command]
pub fn create_new_file(path: String, app_handle: AppHandle, state: State<AppState>) -> Result<(), String> {
    let p = &state.policy.check_create(&path)?;
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)
        .map_err(|e| e.to_string())?;
    worker(&app_handle).submit(Job::Paths(vec![p.clone()]));
    Ok(())
}

// ---------------------------------------------------------------------------
// Commands — config
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_config(state: State<AppState>) -> Result<ConfigDto, String> {
    let cfg = state.app_cfg.lock().unwrap();
    Ok(ConfigDto::from_cfg(&cfg))
}

#[tauri::command]
pub fn set_allowed_extensions(
    extensions: Vec<String>,
    state: State<AppState>,
    app_handle: AppHandle,
) -> Result<ConfigDto, String> {
    // Normalise: strip leading dots, lowercase, trim, drop blanks, dedupe.
    let mut cleaned: Vec<String> = Vec::new();
    for ext in extensions {
        let e = ext.trim().trim_start_matches('.').to_lowercase();
        if !e.is_empty() && !cleaned.contains(&e) {
            cleaned.push(e);
        }
    }

    let dto = state.change_config(|cfg| cfg.allowed_extensions = cleaned)?;

    // Which files qualify changed, and previously excluded files now need
    // adding and vice versa: wipe and rebuild on the indexing worker. The
    // settings window gets its answer now; the final index_updated follows.
    worker(&app_handle).submit(Job::Rebuild);
    Ok(dto)
}

#[tauri::command]
pub fn set_index_extensionless(
    value: bool,
    state: State<AppState>,
    app_handle: AppHandle,
) -> Result<ConfigDto, String> {
    let dto = state.change_config(|cfg| cfg.index_extensionless = value)?;

    worker(&app_handle).submit(Job::Rebuild);
    Ok(dto)
}

/// Settings › General › Updates: look for a new version at launch and once a
/// day (updates.rs reads it before each check, so it takes effect at once).
#[tauri::command]
pub fn set_check_updates(value: bool, state: State<AppState>) -> Result<ConfigDto, String> {
    state.change_config(|cfg| cfg.check_updates = value)
}

/// Settings › Shortcuts: every changed key, in place of those kept. The windows hear of it, and the
/// menu bar is built again with them.
#[tauri::command]
pub fn set_shortcuts(shortcuts: std::collections::BTreeMap<String, oculus::config::OwnKeys>, app_handle: AppHandle) -> Result<ConfigDto, String> {
    crate::menu::check_keys(&shortcuts)?;
    let dto = app_handle.state::<AppState>().change_config(|cfg| cfg.shortcuts = shortcuts)?;
    crate::menu::refresh(&app_handle);
    let _ = app_handle.emit("shortcuts-changed", &dto.shortcuts);
    Ok(dto)
}

/// Show or hide hidden files (and `.env` files even where `.gitignore` lists
/// them): Settings › Files, or View › Show Hidden Files.
#[tauri::command]
pub fn set_show_hidden(value: bool, app_handle: AppHandle) -> Result<ConfigDto, String> {
    apply_show_hidden(&app_handle, value)
}

pub fn apply_show_hidden(app: &AppHandle, value: bool) -> Result<ConfigDto, String> {
    let state = app.state::<AppState>();
    let dto = state.change_config(|cfg| cfg.show_hidden = value)?;
    crate::menu::set_show_hidden_checked(app, value);
    let _ = app.emit("show-hidden-changed", value);
    // A scan adds the hidden files, or drops them; no wipe needed.
    worker(app).submit(Job::All);
    Ok(dto)
}

/// Replace what the user leaves out of the index, and scan again at once.
#[tauri::command]
pub fn set_ignore_patterns(
    patterns: Vec<String>,
    app_handle: AppHandle,
    state: State<AppState>,
) -> Result<ConfigDto, String> {
    // One already there that can't be used doesn't stand in the way of the rest.
    let there = state.app_cfg.lock().unwrap().ignore_patterns.clone();
    for p in patterns.iter().filter(|p| !there.contains(p)) {
        oculus::exclude::check(p).map_err(|e| format!("{p}: {e}"))?;
    }
    // The list came from what the app knew: what the command line added or took away since stays so.
    let dto = state.change_config(|cfg| {
        let since = std::mem::replace(&mut cfg.ignore_patterns, patterns);
        cfg.ignore_patterns.retain(|p| since.contains(p) || !there.contains(p));
        for p in since {
            if !there.contains(&p) && !cfg.ignore_patterns.contains(&p) {
                cfg.ignore_patterns.push(p);
            }
        }
    })?;
    worker(&app_handle).submit(Job::Refresh);
    Ok(dto)
}

/// What takes the space in the index (see `oculus::usage`).
#[tauri::command]
pub async fn index_usage() -> Result<usage::Usage, String> {
    blocking(|| {
        with_read_conn(|conn| {
            if !oculus::db::word_index_ready(conn) {
                return Ok(usage::Usage { pending: true, ..Default::default() });
            }
            let load = || Ok(usage::overview(&usage::load(conn)?, &usage::roots(conn)?));
            load().map_err(|e: anyhow::Error| e.to_string())
        })
    })
    .await
}

/// The folders in `parent`, or the indexed folders, by their size in the index.
#[tauri::command]
pub async fn index_usage_folder(parent: Option<String>) -> Result<Vec<usage::Row>, String> {
    blocking(move || {
        with_read_conn(|conn| {
            let load = || Ok(usage::children(&usage::load(conn)?, &usage::roots(conn)?, parent.as_deref()));
            load().map_err(|e: anyhow::Error| e.to_string())
        })
    })
    .await
}

/// What a pattern would leave out of the index, or why it can't be used.
#[tauri::command]
pub async fn exclusion_preview(pattern: String) -> Result<usage::Row, String> {
    blocking(move || {
        with_read_conn(|conn| {
            let files = usage::load(conn).map_err(|e| e.to_string())?;
            let roots = usage::roots(conn).map_err(|e| e.to_string())?;
            usage::preview(&files, &roots, &pattern)
        })
    })
    .await
}

// ---------------------------------------------------------------------------
// Background watcher thread
// ---------------------------------------------------------------------------

/// Watch the indexed folders and hand what changes to the indexing worker.
/// The watcher reads the current folders and settings as it goes, so folders
/// added after launch are watched too.
pub fn start_watcher(handle: AppHandle) {
    let roots = handle.clone();
    let cfg = handle.clone();
    oculus::watcher::spawn(
        move || roots.state::<AppState>().policy.roots(),
        move || cfg.state::<AppState>().app_cfg.lock().unwrap().to_index_config(),
        move |paths| worker(&handle).submit(Job::Paths(paths)),
    );
}

// ---------------------------------------------------------------------------
// Window helpers
// ---------------------------------------------------------------------------

/// Open the settings window, or raise it if it's already open (possibly behind
/// the main window, or minimised). Created here rather than from the page so
/// no webview needs the permission to create windows. `show` is the place in
/// it to open at (see `SettingsPlace` in ui/src/lib/tauri.ts).
#[tauri::command]
pub async fn open_settings_window(show: Option<serde_json::Value>, app: AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("settings") {
        if let Some(show) = &show {
            let _ = w.emit_to("settings", "settings-show", show);
        }
        let _ = w.unminimize(); // no-op if it isn't minimised
        let _ = w.show();
        return w.set_focus().map_err(|e| e.to_string());
    }
    let builder = tauri::WebviewWindowBuilder::new(
        &app,
        "settings",
        tauri::WebviewUrl::App("settings.html".into()),
    )
    .title("Kairo Settings")
    .inner_size(860.0, 640.0)
    .center()
    .resizable(false)
    // Tauri intercepts drag-drop at the webview level by default, which
    // swallows HTML5 dragstart/drop inside the page. The settings window has
    // no use for native file drops but does need in-page dragging (path
    // reordering), so opt out here. The main window keeps it enabled — that
    // is how files are dropped onto panes.
    .disable_drag_drop_handler()
    .on_web_resource_request(|request, response| crate::drawing::policy(&request, response));
    // JSON is a JavaScript expression, whatever the names in it.
    let builder = match &show {
        Some(show) => builder.initialization_script(format!("window.__SETTINGS_SHOW__ = {show};")),
        None => builder,
    };
    #[cfg(target_os = "macos")]
    let builder = builder
        .transparent(true)
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    // Elsewhere the page's own header has the close button (OCU-65).
    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false);
    builder.build().map_err(|e| e.to_string())?;
    Ok(())
}

/// The guide at `topic` (a name in guide/), asked for in Settings › About: in the document window in
/// use, or, with none open, in the last one, back again. A name is all that is passed on.
#[tauri::command]
pub async fn open_guide(topic: String, app: AppHandle) -> Result<(), String> {
    if topic.len() > 80 || !topic.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)) {
        return Err("not a topic of the guide".into());
    }
    match crate::windows::current(&app) {
        Some(w) => {
            app.emit_to(w.label(), "open-guide", topic).map_err(|e| e.to_string())?;
            let _ = w.unminimize();
            w.set_focus().map_err(|e| e.to_string())
        }
        None => {
            let init = crate::windows::WindowInit { guide: Some(topic), ..Default::default() };
            crate::windows::reopen(&app, init).map(|_| ()).map_err(|e| e.to_string())
        }
    }
}

/// This window has saved or given up its documents after a Quit and agrees; `answer` goes for the
/// other windows too, and the app exits once all have agreed.
#[tauri::command]
pub fn confirm_quit(window: WebviewWindow, app: AppHandle, answer: crate::windows::QuitAnswer) {
    crate::windows::quit_approved(&app, window.label(), answer);
}

/// The transfers that end if this window closes now.
#[tauri::command]
pub fn transfers_ending(window: WebviewWindow, app: AppHandle) -> Vec<String> {
    crate::windows::transfers_ending_with(&app, window.label())
}

/// What this window would lose if it closed now, for the one question of a Quit.
#[tauri::command]
pub fn window_work(window: WebviewWindow, app: AppHandle, work: crate::windows::Work) {
    crate::windows::set_work(&app, window.label(), work);
}

/// What was just dropped on this window is to be opened (not uploaded to a host).
#[tauri::command]
pub fn take_drop(window: WebviewWindow, app: AppHandle) {
    crate::windows::take_drop(&app, window.label());
}

/// This window's user cancelled the Quit.
#[tauri::command]
pub fn cancel_quit(app: AppHandle) {
    crate::windows::quit_cancelled(&app);
}

/// Quit chosen in the page's menu (Linux): asks as the menu bar's Quit does.
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    crate::windows::request_quit(&app);
}

/// Open a new document window, empty or holding one tab (Move to New Window).
#[tauri::command]
pub async fn open_main_window(open: Option<crate::windows::OpenTab>, app: AppHandle) -> Result<(), String> {
    crate::windows::open_new(&app, open).map(|_| ()).map_err(|e| e.to_string())
}

/// A tab of this window was dragged out and let go at `(x, y)` (client
/// coordinates, outside the page): it moves into the document window there, or
/// opens in a new window at that point. Answers "moved" or "opened"; the page
/// then drops its own tab.
#[tauri::command]
pub async fn drop_tab_outside(
    tab: crate::windows::OpenTab,
    x: f64,
    y: f64,
    window: WebviewWindow,
    app: AppHandle,
) -> Result<crate::windows::DropOutcome, String> {
    crate::windows::drop_tab(&app, &window, tab, x, y)
}

// ---------------------------------------------------------------------------
// Window vibrancy (macOS)
// ---------------------------------------------------------------------------

/// Put the native frosted material behind a window, or take it away for a
/// matte window (the page then paints an opaque background over the gap).
pub fn apply_material(window: &WebviewWindow, matte: bool) {
    #[cfg(target_os = "macos")]
    {
        use window_vibrancy::{apply_vibrancy, clear_vibrancy, NSVisualEffectMaterial, NSVisualEffectState};
        let _ = if matte {
            clear_vibrancy(window).map(|_| ())
        } else {
            apply_vibrancy(window, NSVisualEffectMaterial::Sidebar, Some(NSVisualEffectState::Active), None)
        };
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (window, matte);
}

/// Tell the system which appearance the app shows: "light", "dark", or anything
/// else for the system's own. The native parts then match the page: the window
/// frame and its buttons, menus and pop-ups, and the material behind the window.
/// Without it a Light interface on a dark system kept a dark window frame.
#[tauri::command]
pub fn set_app_theme(theme: Option<String>, app: AppHandle) {
    let theme = match theme.as_deref() {
        Some("light") => Some(tauri::Theme::Light),
        Some("dark") => Some(tauri::Theme::Dark),
        _ => None,
    };
    app.set_theme(theme);
}

/// Set one window's material: `matte` as given (the settings window previewing
/// an unapplied choice), or the saved setting when omitted.
#[tauri::command]
pub fn apply_window_vibrancy(app: AppHandle, label: String, matte: Option<bool>, state: State<AppState>) {
    let matte = matte.unwrap_or_else(|| state.app_cfg.lock().unwrap().matte_window);
    if let Some(window) = app.get_webview_window(&label) {
        apply_material(&window, matte);
    }
}

/// Switch every window between translucent and matte, and remember the choice
/// so windows open with it.
#[tauri::command]
pub fn set_window_material(matte: bool, app: AppHandle, state: State<AppState>) -> Result<(), String> {
    if state.app_cfg.lock().unwrap().matte_window != matte {
        state.change_config(|cfg| cfg.matte_window = matte)?;
    }
    for window in app.webview_windows().values().filter(|w| w.label() != crate::drawing::LABEL) {
        apply_material(window, matte);
    }
    Ok(())
}

// ── Regex Checker (see oculus::regex_check) ─────────────────────────────────

/// Run one pattern through each engine asked for (JavaScript runs in the webview).
#[tauri::command]
pub async fn regex_check(
    request: oculus::regex_check::CheckRequest,
) -> Result<Vec<oculus::regex_check::EngineResult>, String> {
    tauri::async_runtime::spawn_blocking(move || oculus::regex_check::check(&request))
        .await
        .map_err(|e| e.to_string())
}

/// Which installed languages the checker can run, where, and which version.
#[tauri::command]
pub async fn regex_engines(
    paths: std::collections::HashMap<oculus::regex_check::Engine, String>,
) -> Result<Vec<oculus::regex_check::Detected>, String> {
    use oculus::regex_check::{detect, Engine};
    tauri::async_runtime::spawn_blocking(move || {
        [Engine::Perl, Engine::Java, Engine::Dotnet]
            .into_iter()
            .map(|e| detect(e, paths.get(&e).map(String::as_str)))
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}
