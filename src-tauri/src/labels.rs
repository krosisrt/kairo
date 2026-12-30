//! The labels of notes and files, for the windows (`oculus::labels`; docs/labels/PLAN.md). Every change is told to
//! all windows with `labels_changed`: the labels as they are now, and the files whose labels changed.

use std::collections::HashSet;
use std::sync::Mutex;

use oculus::config;
use oculus::labels::{FileLabels, Label, Labels};
use oculus::search::{split_labels, SearchOptions};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::commands::{blocking, grant_path, AppState};

/// The store, or why it can't be used: Kairo runs without labels then, and says so where they are asked for.
pub struct LabelStore(Mutex<Result<Labels, String>>);

impl LabelStore {
    pub fn open() -> LabelStore {
        let opened = config::data_dir().and_then(|d| Labels::open(&d.join("labels.db"), &d.join("backups")));
        if let Err(e) = &opened {
            oculus::say_err!("the labels can't be opened: {e}");
        }
        LabelStore(Mutex::new(opened.map_err(|e| format!("The labels can't be opened: {e}"))))
    }
}

#[derive(serde::Serialize, Clone)]
pub struct LabelsState {
    labels: Vec<Label>,
    files: Vec<FileLabels>,
}

fn with<T>(app: &AppHandle, f: impl FnOnce(&mut Labels) -> anyhow::Result<T>) -> Result<T, String> {
    let store = app.state::<LabelStore>();
    // A panic while it was held left at worst a transaction that rolled back.
    let mut slot = store.0.lock().unwrap_or_else(|e| e.into_inner());
    match slot.as_mut() {
        Ok(labels) => f(labels).map_err(|e| e.to_string()),
        Err(e) => Err(e.clone()),
    }
}

/// Changes the store and tells the windows.
fn change(app: &AppHandle, f: impl FnOnce(&mut Labels) -> anyhow::Result<Vec<FileLabels>>) -> Result<(), String> {
    let state = with(app, |l| {
        let files = f(l)?;
        Ok(LabelsState { labels: l.labels()?, files })
    })?;
    let _ = app.emit("labels_changed", state);
    Ok(())
}

/// What happened to files on the disk: their labels follow. It never fails what caused it.
pub fn follow(app: &AppHandle, f: impl FnOnce(&mut Labels) -> anyhow::Result<Vec<FileLabels>>) {
    let told = with(app, |l| {
        let files = f(l)?;
        Ok(if files.is_empty() { None } else { Some(LabelsState { labels: l.labels()?, files }) })
    });
    match told {
        Ok(Some(state)) => {
            let _ = app.emit("labels_changed", state);
        }
        Ok(None) => {}
        Err(e) => oculus::say_err!("the labels did not follow: {e}"),
    }
}

/// A query without its `label:…`, those labels, and the files that have them all; no files where it names none. A
/// regular expression is taken as it is.
pub type Narrowed = (String, Vec<String>, Option<HashSet<String>>);
pub fn narrow(app: &AppHandle, query: &str, options: &SearchOptions) -> Result<Narrowed, String> {
    if options.regex {
        return Ok((query.to_string(), Vec::new(), None));
    }
    let (names, rest) = split_labels(query);
    if names.is_empty() {
        return Ok((query.to_string(), names, None));
    }
    let only = with(app, |l| l.files_with(&names))?;
    Ok((rest, names, Some(only)))
}

/// Every label and every labelled file.
#[tauri::command]
pub async fn labels_state(app_handle: AppHandle) -> Result<LabelsState, String> {
    blocking(move || with(&app_handle, |l| Ok(LabelsState { labels: l.labels()?, files: l.files()? }))).await
}

/// Returns the new label's id.
#[tauri::command]
pub async fn label_create(name: String, colour: String, tint: String, app_handle: AppHandle) -> Result<i64, String> {
    blocking(move || {
        let mut id = 0;
        change(&app_handle, |l| {
            id = l.create(&name, &colour, &tint)?;
            Ok(Vec::new())
        })?;
        Ok(id)
    })
    .await
}

#[tauri::command]
pub async fn label_update(id: i64, name: Option<String>, colour: Option<String>, tint: Option<String>, app_handle: AppHandle) -> Result<(), String> {
    blocking(move || change(&app_handle, |l| l.update(id, name.as_deref(), colour.as_deref(), tint.as_deref()).map(|()| Vec::new()))).await
}

#[tauri::command]
pub async fn label_order(ids: Vec<i64>, app_handle: AppHandle) -> Result<(), String> {
    blocking(move || change(&app_handle, |l| l.order(&ids))).await
}

#[tauri::command]
pub async fn label_delete(id: i64, app_handle: AppHandle) -> Result<(), String> {
    blocking(move || change(&app_handle, |l| l.delete(id))).await
}

/// Gives a label to files, or takes it from them. A label is given only to files the window may read.
#[tauri::command]
pub async fn label_files(paths: Vec<String>, label: i64, on: bool, app_handle: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let paths = if on {
        paths.iter().map(|p| Ok(state.policy.check_read(p)?.to_string_lossy().into_owned())).collect::<Result<Vec<_>, String>>()?
    } else {
        paths
    };
    blocking(move || change(&app_handle, |l| l.assign(&paths, label, on))).await
}

/// The labelled files that are not at their place now (Settings › Labels).
#[tauri::command]
pub async fn labels_missing(app_handle: AppHandle) -> Result<Vec<FileLabels>, String> {
    blocking(move || with(&app_handle, |l| l.missing())).await
}

/// Asks where a missing file is now and gives its labels to the file picked. False: nothing was picked.
#[tauri::command]
pub async fn label_file_find(path: String, window: WebviewWindow, state: State<'_, AppState>) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let old = std::path::Path::new(&path);
    let mut dialog = window.dialog().file().set_parent(&window).set_title("Where Is the File Now?");
    if let Some(dir) = old.ancestors().skip(1).find(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    let Some(chosen) = dialog.blocking_pick_file() else { return Ok(false) };
    let chosen = chosen.into_path().map_err(|e| e.to_string())?.canonicalize().map_err(|e| e.to_string())?;
    grant_path(&state, &chosen);
    let app = window.app_handle().clone();
    blocking(move || change(&app, |l| l.found(&path, &chosen.to_string_lossy()))).await?;
    Ok(true)
}

/// Drops the labels of a file that is not coming back.
#[tauri::command]
pub async fn label_file_forget(path: String, app_handle: AppHandle) -> Result<(), String> {
    blocking(move || change(&app_handle, |l| l.deleted(&path))).await
}
