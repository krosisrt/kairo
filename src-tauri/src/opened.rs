//! Files another app hands Kairo (OCU-37): Finder's Open With, `open -a Kairo a.log`, Skein's
//! "Open Logs in Kairo". macOS delivers them as `RunEvent::Opened`; on Linux they come as
//! arguments, to the first start or, through the single-instance plugin, to the running Kairo
//! (`Kairo.desktop`, from linux/kairo.desktop, declares `MimeType` and `%F`).
//!
//! Each file is granted for reading only (the user chose it, as with a drop, but to view it) and
//! waits for the front document window, which comes forward. That window's page takes what waits
//! for it when it starts and again whenever it hears `files-handed`, so files that arrive before
//! the page listens (a cold start) are not lost.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::commands::{self, AppState};
use crate::windows;

#[derive(Default)]
pub struct Handed {
    /// Files waiting for a window's page, by window label.
    waiting: Mutex<HashMap<String, Vec<String>>>,
    /// Files handed over before the windows existed (before setup ran).
    early: Mutex<Vec<PathBuf>>,
}

/// The files among command-line arguments: not options, made absolute against `cwd`. A
/// `file://` URL (a launcher's `%U`) counts as its path.
#[cfg(any(not(target_os = "macos"), test))]
pub fn files_in_args<I: IntoIterator<Item = String>>(args: I, cwd: &std::path::Path) -> Vec<PathBuf> {
    args.into_iter()
        .filter(|a| !a.is_empty() && !a.starts_with('-'))
        .map(|a| match tauri::Url::parse(&a).ok().filter(|u| u.scheme() == "file") {
            Some(url) => url.to_file_path().unwrap_or_else(|_| PathBuf::from(&a)),
            None => cwd.join(&a),
        })
        .collect()
}

/// The files among the URLs macOS hands over.
#[cfg(target_os = "macos")]
pub fn files_in_urls(urls: &[tauri::Url]) -> Vec<PathBuf> {
    urls.iter().filter(|u| u.scheme() == "file").filter_map(|u| u.to_file_path().ok()).collect()
}

/// Open `paths` read-only in the front document window and bring it forward. Anything but an
/// existing file is skipped.
pub fn hand(app: &AppHandle, paths: Vec<PathBuf>) {
    let files: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file()).collect();
    if files.is_empty() {
        return;
    }
    let Some(handed) = app.try_state::<Handed>() else { return };
    // Before setup: no window to give them to yet (see `flush_early`).
    if app.try_state::<windows::Session>().is_none() {
        handed.early.lock().unwrap().extend(files);
        return;
    }
    match windows::front(app) {
        Ok(w) => {
            show(&w, files);
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
        Err(e) => oculus::say_err!("could not open a window for the files handed over: {e}"),
    }
}

/// The same in this window, which is in front already: a session's logs.
pub fn show(window: &WebviewWindow, files: Vec<PathBuf>) {
    let state = window.state::<AppState>();
    let shown: Vec<String> = files
        .iter()
        .map(|f| {
            commands::grant_read(&state, f);
            f.canonicalize().unwrap_or_else(|_| f.clone()).to_string_lossy().into_owned()
        })
        .collect();
    window.state::<Handed>().waiting.lock().unwrap().entry(window.label().to_string()).or_default().extend(shown);
    let _ = window.emit_to(window.label(), "files-handed", ());
}

/// Once setup has made the windows: the files handed over before it.
pub fn flush_early(app: &AppHandle) {
    let early = std::mem::take(&mut *app.state::<Handed>().early.lock().unwrap());
    hand(app, early);
}

/// The files waiting for the calling window's page (see the module comment).
#[tauri::command]
pub fn take_handed_files(window: WebviewWindow, handed: State<Handed>) -> Vec<String> {
    let files = handed.waiting.lock().unwrap().remove(window.label()).unwrap_or_default();
    for f in &files {
        oculus::say_err!("kairo: opening {f} in {}, read-only (handed over)", window.label());
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn files_in_args_skips_options_and_resolves_against_cwd() {
        let cwd = Path::new("/home/u/logs");
        let got = files_in_args(args(&["--new-window", "a.log", "/var/log/b.log", "", "-x"]), cwd);
        assert_eq!(got, vec![PathBuf::from("/home/u/logs/a.log"), PathBuf::from("/var/log/b.log")]);
    }

    #[test]
    fn files_in_args_reads_file_urls() {
        let got = files_in_args(args(&["file:///tmp/with%20space.log"]), Path::new("/"));
        assert_eq!(got, vec![PathBuf::from("/tmp/with space.log")]);
    }
}
