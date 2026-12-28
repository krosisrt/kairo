//! The saved queries for the UI (SKEIN-68, docs/postgres/PROPOSAL.md §7): the files of
//! `queries/`, the databases each applies to, saving and deleting. Nothing here runs one.

use crate::hosts::Hosts;
use serde::Serialize;
use skein::macros::Fit;
use skein::queries::{Query, QueryFile, Store};
use tauri::{AppHandle, Emitter, State};

fn store(state: &Hosts) -> Result<&Store, String> {
    state.query_store.as_ref().ok_or_else(|| "Kairo has no config folder for queries".into())
}

/// The tabs, the list and the other windows read the queries again, as when a file changes.
fn changed(app: &AppHandle) {
    let _ = app.emit("hosts-changed", ());
}

/// A database host a query applies to, and how closely.
#[derive(Serialize)]
pub struct Place {
    host: String,
    fit: Fit,
}

#[derive(Serialize)]
pub struct Listed {
    #[serde(flatten)]
    file: QueryFile,
    /// In the host list's order.
    databases: Vec<Place>,
}

#[tauri::command]
pub fn queries_list(state: State<'_, Hosts>) -> Result<Vec<Listed>, String> {
    let files = store(&state)?.files(&state.macros().macros);
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let settings = state.settings().unwrap_or_default();
    let databases: Vec<(String, String, Vec<String>)> = state
        .read_store(|s| s.list())
        .into_iter()
        .filter(|c| skein::connect::is_database(&c.kind))
        .map(|c| {
            let groups = state.groups_of(&settings, &c.name);
            (c.kind, c.name, groups)
        })
        .collect();
    Ok(files
        .into_iter()
        .map(|file| {
            let fits = |q: &Query| {
                databases
                    .iter()
                    .filter_map(|(kind, name, groups)| {
                        let groups: Vec<&str> = groups.iter().map(String::as_str).collect();
                        Some(Place { host: name.clone(), fit: q.fit(kind, name, &groups)? })
                    })
                    .collect()
            };
            Listed { databases: file.query.as_ref().map(fits).unwrap_or_default(), file }
        })
        .collect())
}

#[derive(Clone, Serialize)]
struct Renamed {
    from: String,
    to: String,
}

/// Saves a query with its settings; `file`: the one it was read from (None for a new one).
/// Returns its file.
#[tauri::command]
pub fn query_save(state: State<'_, Hosts>, app: AppHandle, file: Option<String>, query: Query) -> Result<String, String> {
    let saved = store(&state)?.save(file.as_deref(), &query, &state.macros().macros)?;
    // The tabs that hold it follow, in every window.
    if let Some(from) = file.filter(|f| *f != saved) {
        let _ = app.emit("query-renamed", Renamed { from, to: saved.clone() });
    }
    changed(&app);
    Ok(saved)
}

/// Saves a query's text alone. False: the file no longer holds `was`, and nothing is written.
#[tauri::command]
pub fn query_save_text(state: State<'_, Hosts>, app: AppHandle, file: String, sql: String, was: String) -> Result<bool, String> {
    let saved = store(&state)?.save_text(&file, &sql, &was)?;
    if saved {
        changed(&app);
    }
    Ok(saved)
}

#[tauri::command]
pub fn query_delete(state: State<'_, Hosts>, app: AppHandle, file: String) -> Result<(), String> {
    store(&state)?.delete(&file)?;
    changed(&app);
    Ok(())
}
