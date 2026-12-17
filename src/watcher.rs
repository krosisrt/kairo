use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use anyhow::Result;
use notify_debouncer_mini::{new_debouncer, notify::RecursiveMode, DebouncedEvent};

use crate::config::IndexConfig;
use crate::db;
use crate::indexer;

/// Duration to wait after the last event before triggering a re-index.
const DEBOUNCE: Duration = Duration::from_secs(2);

/// Watch all indexed folders and incrementally re-index on any change.
///
/// Runs until the process is interrupted (Ctrl+C).
/// Uses FSEvents on macOS via the `notify` crate, debounced to avoid
/// hammering the database during rapid writes (e.g. log rotation).
pub fn watch(cfg: &IndexConfig) -> Result<()> {
    let db_path = crate::config::db_path()?;
    let mut conn = db::open(&db_path)?;

    // Load the set of tracked root folders.
    let roots: Vec<PathBuf> = {
        let mut stmt = conn.prepare("SELECT path FROM indexed_folders")?;
        let result: Vec<PathBuf> = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .map(PathBuf::from)
            .collect();
        result
    };

    if roots.is_empty() {
        println!("No indexed folders found. Use `oculus index <folder>` first.");
        return Ok(());
    }

    println!("Watching {} folder(s) for changes (Ctrl+C to stop):", roots.len());
    for r in &roots {
        println!("  {}", r.display());
    }

    let (tx, rx) = std::sync::mpsc::channel();
    let mut debouncer = new_debouncer(DEBOUNCE, tx)?;

    for root in &roots {
        debouncer
            .watcher()
            .watch(root, RecursiveMode::Recursive)?;
    }

    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(events)) => {
                let paths = changed_paths(events, &rx, cfg);
                if paths.is_empty() {
                    continue;
                }
                match indexer::index_paths(&mut conn, &roots, &paths, cfg) {
                    Ok(changes) if !changes.is_empty() => println!(
                        "{} file(s) updated, {} removed.",
                        changes.upserted.len(),
                        changes.removed.len()
                    ),
                    Ok(_) => {}
                    Err(e) => eprintln!("Error re-indexing: {e}"),
                }
            }
            Ok(Err(e)) => {
                eprintln!("Watch error: {:?}", e);
            }
            // Timeout — just loop and keep watching.
            Err(RecvTimeoutError::Timeout) => {}
            // Channel closed — notify was dropped, exit.
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    // Channel closed — notify was dropped, exit.
    Ok(())
}

// ---------------------------------------------------------------------------
// Tauri / GUI helper
// ---------------------------------------------------------------------------

type DebouncedResult = std::result::Result<Vec<DebouncedEvent>, notify_debouncer_mini::notify::Error>;

/// Spawn a background thread that watches the indexed folders and reports the
/// paths that changed — it doesn't index them itself, so a GUI can feed them to
/// its own indexing worker (one writer, changes applied in order).
///
/// `roots` is asked again every second, so folders added or removed after
/// launch are watched or dropped (a watcher that captured them once at
/// startup never saw a folder added later, and none at all when the app
/// started with no folders). `cfg` likewise supplies the current settings.
pub fn spawn<R, C, F>(roots: R, cfg: C, on_change: F)
where
    R: Fn() -> Vec<PathBuf> + Send + 'static,
    C: Fn() -> IndexConfig + Send + 'static,
    F: Fn(Vec<PathBuf>) + Send + 'static,
{
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel::<DebouncedResult>();
        let Ok(mut debouncer) = new_debouncer(DEBOUNCE, tx) else { return };
        let mut watched: HashSet<PathBuf> = HashSet::new();

        loop {
            let wanted: HashSet<PathBuf> = roots().into_iter().collect();
            for gone in watched.difference(&wanted) {
                let _ = debouncer.watcher().unwatch(gone);
            }
            for new in wanted.difference(&watched) {
                if let Err(e) = debouncer.watcher().watch(new, RecursiveMode::Recursive) {
                    eprintln!("cannot watch {}: {e}", new.display());
                }
            }
            watched = wanted;

            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(Ok(events)) => {
                    let paths = changed_paths(events, &rx, &cfg());
                    if !paths.is_empty() {
                        on_change(paths);
                    }
                }
                Ok(Err(_)) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
}

/// The distinct paths behind a batch of events — plus anything that queued
/// behind it (a burst of writes, from a build or a checkout, otherwise arrives
/// as one batch per debounce window) — minus those in ignored places.
fn changed_paths(
    events: Vec<DebouncedEvent>,
    rx: &std::sync::mpsc::Receiver<DebouncedResult>,
    cfg: &IndexConfig,
) -> Vec<PathBuf> {
    let mut paths: HashSet<PathBuf> = events.into_iter().map(|e| e.path).collect();
    while let Ok(Ok(more)) = rx.try_recv() {
        paths.extend(more.into_iter().map(|e| e.path));
    }
    paths.retain(|p| !is_ignored(p, cfg));
    paths.into_iter().collect()
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// True when `path` matches one of the configured ignore patterns.
///
/// Without this the watcher re-indexes on churn it would then throw away: a
/// `cargo build` writing thousands of files under an ignored `target/` used to
/// trigger a full rescan of the containing folder, over and over.
fn is_ignored(path: &std::path::Path, cfg: &IndexConfig) -> bool {
    // Built-in directory skips (target/, node_modules/, .git/, …) — always on,
    // so a build rewriting an ignored tree doesn't wake a rescan the indexer
    // would then throw away.
    if path
        .components()
        .any(|c| crate::file_utils::is_ignored_dir(&c.as_os_str().to_string_lossy()))
    {
        return true;
    }
    if cfg.ignore_patterns.is_empty() {
        return false;
    }
    let text = path.to_string_lossy();
    cfg.ignore_patterns.iter().any(|pattern| {
        let needle = pattern.trim_matches('/').trim_end_matches("/**");
        !needle.is_empty()
            && (text.contains(&format!("/{needle}/")) || text.ends_with(&format!("/{needle}")))
    })
}
