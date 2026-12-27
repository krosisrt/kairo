//! The app's windows, as far as this half needs them. They are the app's own
//! (`src-tauri/src/windows.rs` at the top of the repo), which says how in [`crate::manage`].

use std::path::PathBuf;
use tauri::{AppHandle, Manager, WebviewWindow};

pub struct Windows {
    /// The window the user is working in, if one is open.
    pub current: fn(&AppHandle) -> Option<WebviewWindow>,
    /// All of them, the one the user is working in first.
    pub all: fn(&AppHandle) -> Vec<WebviewWindow>,
    /// Opens a new one.
    pub open: fn(&AppHandle) -> tauri::Result<WebviewWindow>,
    /// Opens files in a tab each of this window, for reading only.
    pub show: fn(&WebviewWindow, Vec<PathBuf>),
    /// A file the page names, as it is on the disk, if the page may read it.
    pub may_read: fn(&AppHandle, &str) -> Result<PathBuf, String>,
}

pub fn may_read(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    (app.state::<Windows>().may_read)(app, path)
}

pub fn current(app: &AppHandle) -> Option<WebviewWindow> {
    (app.state::<Windows>().current)(app)
}

pub fn all(app: &AppHandle) -> Vec<WebviewWindow> {
    (app.state::<Windows>().all)(app)
}

pub fn open(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    (app.state::<Windows>().open)(app)
}

/// Files of the sessions' own (their logs), each in a tab of `window`, for reading only.
pub fn show(window: &WebviewWindow, files: Vec<PathBuf>) {
    (window.state::<Windows>().show)(window, files)
}

/// A window has closed: its sessions and its database connections end with it.
pub fn closed(app: &AppHandle, label: &str) {
    crate::sessions::close_window(app, label);
    app.state::<crate::databases::Databases>().close_window(label);
}
