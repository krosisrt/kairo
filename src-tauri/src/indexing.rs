//! The one thread that writes the index.
//!
//! Every change to the index — a folder added, the launch and periodic
//! re-index, the watcher's changed paths, a rebuild after the extension
//! settings change, the user's own rename/copy/delete — is a `Job` sent here
//! and applied in order on a single connection. Jobs that pile up while one
//! runs are merged first: ten watcher batches become one pass, and a full
//! re-index absorbs everything it covers. (Jobs used to run on threads of their
//! own, each with its own connection, waiting on each other's write locks and
//! sometimes undoing each other.)

use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use oculus::{config, db, indexer};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{AppState, FileEntry, IndexProgress};
use crate::labels;

pub enum Job {
    /// Scan one indexed folder (just added, or picked again).
    Folder(PathBuf),
    /// Scan every indexed folder: at launch and every few minutes.
    All,
    /// The same, asked for by the user: the windows always hear when it's done.
    Refresh,
    /// Wipe and rebuild everything: the set of eligible files changed.
    Rebuild,
    /// Bring these paths up to date: what the watcher saw, or a file operation.
    Paths(Vec<PathBuf>),
    /// Drop the rows of a folder no longer indexed.
    RemoveFolder(String),
    /// Fill the substring index (new in schema v5) from the stored text.
    BuildSubstringIndex,
    /// Fill the definitions index (new in schema v6) from the stored text.
    BuildSymbolIndex,
    /// Give the word index and the text their schema-v9 form (compressed).
    RebuildWordIndex,
}

/// Handle for submitting jobs; managed as Tauri state.
pub struct IndexWorker(Sender<Job>);

impl IndexWorker {
    pub fn submit(&self, job: Job) {
        let _ = self.0.send(job);
    }
}

pub fn start(app: AppHandle) -> IndexWorker {
    let (tx, rx) = channel();
    std::thread::spawn(move || run(app, rx));
    IndexWorker(tx)
}

/// `index_changed`: the outcome of a `Paths` job, for the UI to patch its file
/// list (and reload open documents) instead of fetching everything again.
#[derive(serde::Serialize, Clone)]
struct IndexChanged {
    upserted: Vec<FileEntry>,
    removed: Vec<String>,
}

/// What a batch of pending jobs comes down to.
#[derive(Default)]
struct Plan {
    removals: Vec<String>,
    substring_index: bool,
    symbol_index: bool,
    word_index: bool,
    rebuild: bool,
    all: bool,
    refresh: bool,
    folders: BTreeSet<PathBuf>,
    paths: BTreeSet<PathBuf>,
}

fn merge(jobs: Vec<Job>) -> Plan {
    let mut plan = Plan::default();
    for job in jobs {
        match job {
            Job::RemoveFolder(p) => plan.removals.push(p),
            Job::BuildSubstringIndex => plan.substring_index = true,
            Job::BuildSymbolIndex => plan.symbol_index = true,
            Job::RebuildWordIndex => plan.word_index = true,
            Job::Rebuild => plan.rebuild = true,
            Job::All => plan.all = true,
            Job::Refresh => {
                plan.all = true;
                plan.refresh = true;
            }
            Job::Folder(p) => {
                plan.folders.insert(p);
            }
            Job::Paths(ps) => plan.paths.extend(ps),
        }
    }
    // A rebuild covers every scan; a full scan covers single folders and paths.
    if plan.rebuild || plan.all {
        plan.folders.clear();
        plan.paths.clear();
    }
    let folders = plan.folders.clone();
    plan.paths.retain(|p| !folders.iter().any(|f| p.starts_with(f)));
    plan
}

fn run(app: AppHandle, rx: Receiver<Job>) {
    let mut conn = match config::db_path().and_then(|p| db::open_write(&p)) {
        Ok(c) => c,
        Err(e) => {
            oculus::say_err!("indexing worker: cannot open the database: {e}");
            return;
        }
    };

    while let Ok(first) = rx.recv() {
        let mut jobs = vec![first];
        jobs.extend(rx.try_iter());
        // A panic in one batch must not end this thread: every later change
        // would go unindexed, with nothing to show for it. An open transaction
        // rolls back; the next full scan catches up.
        if catch_unwind(AssertUnwindSafe(|| apply(&app, &mut conn, jobs))).is_err() {
            oculus::say_err!("an indexing job failed; going on with the next");
            let _ = app.emit("index_updated", ());
        }
    }
}

/// Carry out a batch of jobs and tell the windows what changed.
fn apply(app: &AppHandle, conn: &mut rusqlite::Connection, jobs: Vec<Job>) {
    let plan = merge(jobs);

    // Read fresh for every batch: settings may have changed since the last.
    let state = app.state::<AppState>();
    let cfg = state.app_cfg.lock().unwrap().to_index_config();
    let mut full_reload = plan.refresh;

    for path in &plan.removals {
        if let Err(e) = indexer::remove_under(conn, path) {
            oculus::say_err!("removing {path} from the index failed: {e}");
        }
        full_reload = true;
    }

    // A database from before schema v9: its word index and text in the new form, once.
    // A rebuild recreates the table anyway.
    if plan.word_index && !plan.rebuild && !db::word_index_ready(conn) {
        let mut progress = progress_reporter(app, "Compressing the index".to_string());
        if let Err(e) = indexer::rebuild_word_index(conn, &mut progress) {
            oculus::say_err!("rebuilding the word index failed: {e}");
        }
        full_reload = true;
    }

    // A database from before the substring index: fill it, once. A rebuild
    // fills it as it goes, so only mark it ready then.
    if plan.substring_index && !plan.rebuild && !db::substring_index_ready(conn) {
        let mut progress = progress_reporter(app, "Building the substring index".to_string());
        if let Err(e) = indexer::build_substring_index(conn, &mut progress) {
            oculus::say_err!("building the substring index failed: {e}");
        }
        full_reload = true;
    }
    // Likewise the definitions index, after schema v6.
    if plan.symbol_index && !plan.rebuild && !db::symbol_index_ready(conn) {
        let mut progress = progress_reporter(app, "Indexing code symbols".to_string());
        if let Err(e) = indexer::build_symbol_index(conn, &mut progress) {
            oculus::say_err!("building the definitions index failed: {e}");
        }
        full_reload = true;
    }

    // Whether whole folders were looked through: files may have moved while nobody watched.
    let scanned = plan.rebuild || plan.all || !plan.folders.is_empty();

    if plan.rebuild {
        if let Ok(tx) = conn.transaction() {
            // A fresh word index, in its current form whatever it had.
            let _ = tx.execute_batch(&format!(
                "DROP TABLE IF EXISTS file_index; CREATE VIRTUAL TABLE file_index USING fts5({});
                 DELETE FROM file_text;",
                db::WORD_INDEX_COLUMNS
            ));
            let _ = db::tune_fts(&tx);
            let _ = db::set_word_index_ready(&tx, true);
            let _ = tx.execute("INSERT INTO file_trigram(file_trigram) VALUES('delete-all')", []);
            let _ = tx.execute("DELETE FROM symbols", []);
            let _ = tx.execute("DELETE FROM files", []);
            let _ = tx.commit();
        }
        let mut progress = progress_reporter(app, "Rebuilding index".to_string());
        if let Err(e) = indexer::reindex_with_progress(conn, &cfg, &mut progress) {
            oculus::say_err!("index rebuild failed: {e}");
        }
        let _ = conn.execute_batch("INSERT INTO file_index(file_index) VALUES('optimize');");
        let _ = db::set_substring_index_ready(conn, true);
        let _ = db::set_symbol_index_ready(conn, true);
        full_reload = true;
    } else if plan.all {
        // The periodic re-scan usually finds nothing: then the windows
        // needn't fetch every file again.
        match indexer::reindex(conn, &cfg) {
            Ok(changed) => full_reload |= changed > 0,
            Err(e) => oculus::say_err!("re-index failed: {e}"),
        }
    }

    for folder in &plan.folders {
        // Removed again before its scan came up: nothing to do.
        if !is_registered(conn, folder) {
            continue;
        }
        let mut progress = progress_reporter(app, folder.display().to_string());
        if let Err(e) = indexer::index_folder_with_progress(conn, folder, &cfg, &mut progress) {
            oculus::say_err!("indexing {} failed: {e}", folder.display());
        }
        full_reload = true;
    }

    if !plan.paths.is_empty() {
        let roots = state.policy.roots();
        let paths: Vec<PathBuf> = plan.paths.into_iter().collect();
        match indexer::index_paths(conn, &roots, &paths, &cfg) {
            Ok(changes) if !changes.is_empty() => {
                // A labelled file under a new name is among them: its labels come along, before the windows list it.
                let seen: Vec<String> = changes.upserted.iter().map(|r| r.path.clone()).collect();
                labels::follow(app, |l| l.settle_paths(&seen));
                let upserted = changes
                    .upserted
                    .into_iter()
                    .map(|r| FileEntry {
                        name: std::path::Path::new(&r.path)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        path: r.path,
                        file_kind: r.file_kind,
                        size: r.size,
                        mtime: r.mtime,
                    })
                    .collect();
                if !full_reload {
                    let _ = app.emit("index_changed", IndexChanged { upserted, removed: changes.removed });
                }
            }
            Ok(_) => {}
            Err(e) => oculus::say_err!("updating changed paths failed: {e}"),
        }
    }

    if scanned {
        labels::follow(app, |l| l.settle_all(conn));
    }

    // A job may have freed a lot of pages (a removed folder, the word
    // index's v9 rebuild): give the space back once it's worth it. The
    // check is three pragmas, so after every job, launch's included.
    match db::reclaim_free_space(conn, 64 * 1024 * 1024) {
        Ok(true) => oculus::say!("Gave back the database's free space."),
        Ok(false) => {}
        Err(e) => oculus::say_err!("vacuum failed: {e}"),
    }

    if full_reload {
        // A big job leaves a big write-ahead log behind, which SQLite only
        // reuses, never shrinks; fold it into the database and truncate it.
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        let _ = app.emit("index_updated", ());
    }
}

fn is_registered(conn: &rusqlite::Connection, folder: &std::path::Path) -> bool {
    conn.query_row(
        "SELECT 1 FROM indexed_folders WHERE path = ?1",
        [folder.to_string_lossy().as_ref()],
        |_| Ok(()),
    )
    .is_ok()
}

/// `index_progress` events for a scan, one per whole percent rather than one
/// per batch (which would flood the UI on a big folder).
fn progress_reporter(app: &AppHandle, label: String) -> impl FnMut(usize, usize) {
    let app = app.clone();
    let mut last = usize::MAX;
    move |done, total| {
        let pct = if total == 0 { 100 } else { done * 100 / total };
        if pct != last || done == total {
            last = pct;
            let _ = app.emit("index_progress", IndexProgress { folder: label.clone(), done, total });
        }
    }
}
