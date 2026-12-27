//! The log browser's commands (DESIGN §10, SKEIN-53; owner, 2026-12-17): the right-hand Logs
//! panel lists a host's sessions, replays a recording in a tab, opens the text in a file tab,
//! shows the files in Finder and deletes a session. A session is named by its
//! host folder and stem, as the listing gave them; never by a path from the page.
//! What reads many files, or a long one, does so off the main thread.

use crate::sessions::Sessions;
use skein::logging::browse::{self, HostLogs, LogSession};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tauri::{State, WebviewWindow};

/// The most a replay reads (every part together): a longer recording plays with
/// `asciinema play`.
const REPLAY_MAX: u64 = 64 * 1024 * 1024;

fn root(state: &Sessions) -> Result<PathBuf, String> {
    state.log_cfg.as_ref().map(|c| c.root.clone()).ok_or_else(|| "no logs folder".into())
}

fn open_files(state: &Sessions) -> HashSet<PathBuf> {
    state.open_log_files().into_iter().collect()
}

/// The hosts with logs, the most recently written first.
#[tauri::command(async)]
pub fn logs_hosts(state: State<'_, Sessions>) -> Result<Vec<HostLogs>, String> {
    browse::hosts(&root(&state)?).map_err(|e| e.to_string())
}

/// A host's sessions, the newest first.
#[tauri::command(async)]
pub fn logs_sessions(state: State<'_, Sessions>, host: String) -> Result<Vec<LogSession>, String> {
    browse::sessions(&root(&state)?, &host, &open_files(&state)).map_err(|e| e.to_string())
}

/// A session's recordings, each part's text in order, for the replay tab to parse.
#[tauri::command(async)]
pub fn logs_recording(state: State<'_, Sessions>, host: String, stem: String) -> Result<Vec<String>, String> {
    let parts = browse::recordings(&root(&state)?, &host, &stem).map_err(|e| e.to_string())?;
    if parts.is_empty() {
        return Err("this session has no recording".into());
    }
    let size: u64 = parts.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
    if size > REPLAY_MAX {
        return Err(too_long(size, &parts));
    }
    parts
        .iter()
        .map(|p| std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| e.to_string()))
        .collect()
}

/// The command that plays it elsewhere names every part, in order.
fn too_long(size: u64, parts: &[PathBuf]) -> String {
    let play: Vec<String> = parts.iter().map(|p| format!("asciinema play '{}'", p.display().to_string().replace('\'', r"'\''"))).collect();
    format!("the recording is {} MB, too long to replay here: `{}` plays it", size / (1024 * 1024), play.join(" && "))
}

/// The session's text logs (its parts, its debug file) in tabs of the window, for reading only.
#[tauri::command]
pub fn logs_open_text(window: WebviewWindow, state: State<'_, Sessions>, host: String, stem: String) -> Result<(), String> {
    let files = browse::texts(&root(&state)?, &host, &stem).map_err(|e| e.to_string())?;
    if files.is_empty() {
        return Err("this session has no text log".into());
    }
    crate::windows::show(&window, files);
    Ok(())
}

/// The same for the session `log_path` belongs to (a terminal's Open Logs): only a log inside the
/// logs folder.
#[tauri::command]
pub fn logs_open_session(window: WebviewWindow, state: State<'_, Sessions>, log_path: String) -> Result<(), String> {
    let root = root(&state)?.canonicalize().map_err(|e| e.to_string())?;
    let log = Path::new(&log_path).canonicalize().map_err(|e| format!("the log: {e}"))?;
    if !log.starts_with(&root) || log.extension().is_none_or(|x| x != "log") {
        return Err("not one of Kairo's logs".into());
    }
    let files = skein::logging::session_files(&log);
    if files.is_empty() {
        return Err("this session has no log files".into());
    }
    crate::windows::show(&window, files);
    Ok(())
}

/// Shows a session's files in Finder (the file manager on Linux); without a session, the
/// host's folder; without a host, the logs folder.
#[tauri::command]
pub fn logs_reveal(state: State<'_, Sessions>, host: Option<String>, stem: Option<String>) -> Result<(), String> {
    let root = root(&state)?;
    let path = match (host, stem) {
        (Some(h), Some(s)) => browse::first_file(&root, &h, &s).map_err(|e| e.to_string())?,
        (Some(h), None) if browse::plain_name(&h) => root.join(h),
        (None, _) => root,
        _ => return Err("not a folder of the logs".into()),
    };
    if !path.exists() {
        return Err("no such folder".into());
    }
    crate::files::reveal(&path)
}

/// Deletes a session's files (text, recording, parts, debug file); never an open session's.
#[tauri::command(async)]
pub fn logs_delete(state: State<'_, Sessions>, host: String, stem: String) -> Result<usize, String> {
    delete(&state, &host, &stem)
}

fn delete(state: &Sessions, host: &str, stem: &str) -> Result<usize, String> {
    // A session that has made its log but is not listed as open yet would lose it, and write on into nothing.
    let _settled = state.settled();
    browse::delete(&root(state)?, host, stem, &open_files(state)).map_err(|e| e.to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn every_part_of_a_long_recording_is_named() {
        let parts = [PathBuf::from("/logs/a b.cast"), PathBuf::from("/logs/a b.2.cast")];
        let said = too_long(70 * 1024 * 1024, &parts);
        assert!(said.contains("70 MB") && said.contains("asciinema play '/logs/a b.cast' && asciinema play '/logs/a b.2.cast'"), "{said}");
    }

    use skein::logging::LogConfig;

    #[test]
    fn a_log_just_made_is_not_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let state = Sessions::new(Some(LogConfig::with_root(dir.path().join("logs"))));
        let (made, is_made) = std::sync::mpsc::channel();
        std::thread::scope(|t| {
            t.spawn(|| crate::sessions::tests::start_slowly(&state, &dir.path().join("got"), made));
            let text: PathBuf = is_made.recv().unwrap();
            let stem = text.file_stem().unwrap().to_str().unwrap().to_string();
            let refused = delete(&state, "h", &stem);
            assert!(refused.is_err_and(|e| e.contains("still open")));
            assert!(text.exists());
        });
        state.shutdown_all();
    }
}
