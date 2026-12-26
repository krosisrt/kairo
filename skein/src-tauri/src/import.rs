//! The one-off import from the separate Skein app (docs/one-app/PLAN.md §10; `skein::import` does
//! the work). Offered once, by the first window that asks; its page is in Settings › Connections.

use crate::hosts::Hosts;
use serde::Serialize;
pub use skein::import::Source;
use skein::import::{self, Found, Report, Take, TakenSecret, Target};
use skein::secrets::{self, Keychain};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// Where Skein's things are and where they go. The app decides (`src-tauri/src/place.rs`): a copy
/// of it never gets the person's real Skein.
#[derive(Clone, Debug)]
pub struct Place {
    pub from: Source,
    /// Skein's keychain service, which is only read.
    pub service: String,
    /// The name of the folder of its sockets: something answers there while it is open.
    pub sockets: String,
    pub schemes: PathBuf,
    pub themes: PathBuf,
}

pub struct Import {
    place: Option<Place>,
    /// One look or import at a time.
    busy: Mutex<()>,
}

impl Import {
    pub fn new(place: Option<Place>) -> Self {
        Self { place, busy: Mutex::new(()) }
    }
}

#[derive(Serialize)]
pub struct Look {
    folder: PathBuf,
    /// Skein is open: nothing was read, and nothing can be taken.
    open: bool,
    /// Something was taken before.
    taken: bool,
    found: Option<Found>,
}

const OPEN: &str = "Skein is open: quit it, then try again";

/// Kept in the sessions' folder once the import was offered; it says "taken" after one.
fn mark() -> Option<PathBuf> {
    skein::paths::data(".from-skein")
}

fn set_mark(text: &str) -> Result<(), String> {
    let path = mark().ok_or("no data folder")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, text).map_err(|e| e.to_string())
}

fn place(app: &AppHandle) -> Option<Place> {
    app.state::<Import>().place.clone().filter(|p| p.from.exists())
}

/// Runs `f` off the async workers, alone.
async fn alone<T: Send + 'static>(app: &AppHandle, f: impl FnOnce(&AppHandle, &Place) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let place = place(&app).ok_or("there is no Skein on this computer")?;
        let import = app.state::<Import>();
        let _one = import.busy.lock().unwrap_or_else(|e| e.into_inner());
        f(&app, &place)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Whether to offer the import now: Skein's folder is there and it was never offered. True once.
#[tauri::command]
pub fn skein_offer(app: AppHandle) -> bool {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    place(&app).is_some() && mark().is_some_and(|m| !m.exists()) && set_mark("offered\n").is_ok()
}

/// What Skein has; none when it was never on this computer.
#[tauri::command]
pub async fn skein_look(app: AppHandle) -> Result<Option<Look>, String> {
    if place(&app).is_none() {
        return Ok(None);
    }
    alone(&app, |_, p| {
        let open = skein::control::is_open(&p.sockets);
        let scratch = skein::paths::get().ok_or("no data folder")?.data.clone();
        Ok(Some(Look {
            folder: p.from.data.clone(),
            open,
            taken: mark().and_then(|m| std::fs::read_to_string(m).ok()).is_some_and(|t| t.trim() == "taken"),
            found: if open { None } else { Some(import::find(&p.from, &scratch)?) },
        }))
    })
    .await
}

/// Takes what is ticked, all but the passwords.
#[tauri::command]
pub async fn skein_take(app: AppHandle, what: Take) -> Result<Report, String> {
    alone(&app, move |app, p| {
        if skein::control::is_open(&p.sockets) {
            return Err(OPEN.into());
        }
        let data = skein::paths::get().ok_or("no data folder")?.data.clone();
        let to = Target { data, schemes: p.schemes.clone(), themes: p.themes.clone() };
        let hosts = app.state::<Hosts>();
        // The ssh config as it is now: its hosts are the same ones there and here.
        hosts.reload();
        // The logs can take a while, and the store is not needed for them.
        let mut report = hosts.with_store(|s| import::take(&p.from, &to, s, Take { logs: false, ..what }))?;
        hosts.reload();
        crate::connections::changed(app);
        let _ = app.emit("tunnels-changed", ());
        if what.logs {
            report.logs = Some(import::take_logs(&p.from, &to));
        }
        set_mark("taken\n")?;
        Ok(report)
    })
    .await
}

/// One password, by its name. On macOS the system asks the user, as another app made it; an error
/// is a no.
#[tauri::command]
pub async fn skein_take_secret(app: AppHandle, name: String) -> Result<TakenSecret, String> {
    alone(&app, move |_, p| import::take_secret(|n| secrets::read_of(&p.service, n), &Keychain, &name)).await
}
