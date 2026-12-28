//! Settings › Library (SKEIN-13, docs/macros/PLAN.md): the macro files and the aliases for the
//! editor, saving and deleting them, Import… and Export… (the panels opened here, so the page
//! never names a path), and Run on the current tab.

use crate::hosts::Hosts;
use serde::{Deserialize, Serialize};
use skein::library::Item;
use skein::macros::{self, Alias, Macro, MacroFile, Store};
use skein::queries;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

/// A file picked for Import… is small; anything larger is not a macro file.
const MAX_IMPORT_BYTES: u64 = 512 * 1024;

fn store(state: &Hosts) -> Result<&Store, String> {
    state.macro_store.as_ref().ok_or_else(|| "Kairo has no config folder for macros".into())
}

/// The editor's list changed: the host list (warnings) and every terminal re-read the macros.
fn changed(app: &AppHandle) {
    let _ = app.emit("hosts-changed", ());
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroList {
    files: Vec<MacroFile>,
    aliases: Vec<Alias>,
    /// Problems in aliases.toml, as the host list shows them.
    alias_warnings: Vec<String>,
    /// What the split of an old macros.toml did, this run.
    split_note: Option<String>,
}

#[tauri::command]
pub fn macros_list(state: State<'_, Hosts>) -> Result<MacroList, String> {
    let store = store(&state)?;
    let all = store.load();
    Ok(MacroList {
        files: store.files(),
        aliases: all.aliases,
        alias_warnings: all.warnings.into_iter().filter(|w| w.starts_with("aliases.toml")).collect(),
        split_note: state.split_note.lock().unwrap().clone(),
    })
}

/// Saves a macro; `file`: the one it was read from (None for a new macro). Returns its file.
#[tauri::command]
pub fn macro_save(state: State<'_, Hosts>, app: AppHandle, file: Option<String>, item: Macro) -> Result<String, String> {
    // No key does two things (SKEIN-68): a saved query's works in every tab.
    let taken = item.keys.as_deref().and_then(|k| state.query_store.as_ref()?.with_keys(k));
    if let (Some(q), Some(k)) = (taken, &item.keys) {
        return Err(format!("{k} is the shortcut of the saved query {q:?}"));
    }
    let saved = store(&state)?.save(file.as_deref(), &item)?;
    changed(&app);
    Ok(saved)
}

#[tauri::command]
pub fn macro_delete(state: State<'_, Hosts>, app: AppHandle, file: String) -> Result<(), String> {
    store(&state)?.delete(&file)?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn aliases_save(state: State<'_, Hosts>, app: AppHandle, aliases: Vec<Alias>) -> Result<(), String> {
    store(&state)?.save_aliases(&aliases)?;
    changed(&app);
    Ok(())
}

/// The starter macros there from the first run (SKEIN-38, owner 2026-12-15): at start, those
/// this machine has not been offered yet are added, a name in use left alone.
pub fn seed_starter(app: &AppHandle) {
    let hosts = app.state::<Hosts>();
    let Ok(store) = store(&hosts) else { return };
    match store.seed_starter(&macros::starter()) {
        Ok(added) if !added.is_empty() => changed(app),
        Ok(_) => {}
        Err(e) => eprintln!("skein: starter macros: {e}"),
    }
}

/// A starter macro (SKEIN-35) and whether a macro of that name is there already.
#[derive(Serialize)]
pub struct Starter {
    #[serde(rename = "macro")]
    item: Macro,
    present: bool,
}

/// Settings › Library › Restore starter macros: the set this system offers, each marked when a
/// macro of its name exists; the missing ones (deleted) can be added back.
#[tauri::command]
pub fn macros_starter(state: State<'_, Hosts>) -> Result<Vec<Starter>, String> {
    let taken: Vec<String> = store(&state)?.files().into_iter().filter_map(|f| f.item.map(|m| m.name)).collect();
    Ok(macros::starter().into_iter().map(|m| Starter { present: taken.contains(&m.name), item: m }).collect())
}

/// Adds the starter macros picked, by name, one file each; a name already in use is left as it
/// is (never overwritten). Returns the names added.
#[tauri::command]
pub fn macros_add_starter(state: State<'_, Hosts>, app: AppHandle, names: Vec<String>) -> Result<Vec<String>, String> {
    let store = store(&state)?;
    let taken: Vec<String> = store.files().into_iter().filter_map(|f| f.item.map(|m| m.name)).collect();
    let mut added = Vec::new();
    for m in macros::starter().into_iter().filter(|m| names.contains(&m.name) && !taken.contains(&m.name)) {
        store.save(None, &m)?;
        added.push(m.name);
    }
    if !added.is_empty() {
        changed(&app);
    }
    Ok(added)
}

/// Which of the two (docs/commands/PROPOSAL.md).
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Macro,
    Query,
}

#[derive(Serialize)]
pub struct Imported {
    kind: Kind,
    /// The files written, in order.
    files: Vec<String>,
    /// What was left out, and names changed because they were taken.
    notes: Vec<String>,
}

/// Import…: the Open panel as a sheet on the Settings window; a macro file, an old macros.toml with
/// several, or a query's `.sql` file. A name already in use gets " 2", " 3"…
#[tauri::command]
pub async fn macro_import(window: WebviewWindow, state: State<'_, Hosts>, app: AppHandle) -> Result<Option<Imported>, String> {
    use tauri_plugin_dialog::DialogExt;
    let store = store(&state)?.clone();
    let picked = window.dialog().file().set_parent(&window).set_title("Import a macro or a query").add_filter("Macro or query", &["toml", "sql"]).blocking_pick_file();
    let Some(picked) = picked else { return Ok(None) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_IMPORT_BYTES {
        return Err("that is not a macro or a query file".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|_| "that file is not text".to_string())?;
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("sql")) {
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let got = import_query(&state, &name, &text)?;
        changed(&app);
        return Ok(Some(got));
    }
    let (found, mut notes) = macros::parse_import(&text)?;
    let mut files = Vec::new();
    for mut m in found {
        let wanted = m.name.clone();
        m.name = store.folder().free_name(&wanted);
        if m.name != wanted {
            notes.push(format!("{wanted:?} was taken: imported as {:?}", m.name));
        }
        files.push(store.save(None, &m)?);
    }
    changed(&app);
    Ok(Some(Imported { kind: Kind::Macro, files, notes }))
}

/// A query's file, taken in. Its shortcut stays behind when something here has it.
fn import_query(state: &Hosts, name: &str, text: &str) -> Result<Imported, String> {
    let store = state.query_store.as_ref().ok_or("Kairo has no config folder for queries")?;
    let mut q = queries::Query::read(name, text)?;
    let mut notes = Vec::new();
    let wanted = std::mem::take(&mut q.name);
    q.name = store.folder().free_name(&wanted);
    if q.name != wanted {
        notes.push(format!("{wanted:?} was taken: imported as {:?}", q.name));
    }
    if let Some(k) = q.keys.clone() {
        let form = macros::keys_form(&k);
        let of_macro = state.macros().macros.into_iter().find(|m| m.keys.as_deref().is_some_and(|k| macros::keys_form(k) == form)).map(|m| m.name);
        if let Some(who) = of_macro.or_else(|| store.with_keys(&k)) {
            notes.push(format!("{k} is the shortcut of {who:?}: imported without it"));
            q.keys = None;
        }
    }
    let file = store.save(None, &q, &state.macros().macros)?;
    Ok(Imported { kind: Kind::Query, files: vec![file], notes })
}

/// Export…: the Save panel as a sheet, offering the file's own name; the file is copied there.
#[tauri::command]
pub async fn macro_export(window: WebviewWindow, state: State<'_, Hosts>, kind: Kind, file: String) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let (text, what, ext) = match kind {
        Kind::Macro => (store(&state)?.folder().text(&file)?, "macro", "toml"),
        Kind::Query => (state.query_store.as_ref().ok_or("Kairo has no config folder for queries")?.folder().text(&file)?, "query", "sql"),
    };
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(format!("Export the {what}"))
        .set_file_name(format!("{file}.{ext}"))
        .add_filter(if kind == Kind::Macro { "Macro" } else { "Query" }, &[ext])
        .blocking_save_file();
    let Some(picked) = picked else { return Ok(false) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Run on the current tab: the macro as it stands in the editor (saved or not), checked, sent to
/// the terminal window used last, which comes forward and runs it on its current tab.
#[tauri::command]
pub fn macro_test(app: AppHandle, item: Macro) -> Result<(), String> {
    macros::check_macro(&item)?;
    let w = crate::windows::current(&app).ok_or("no terminal window is open")?;
    let _ = w.unminimize();
    let _ = w.set_focus();
    app.emit_to(w.label(), "macro-test", item).map_err(|e| e.to_string())
}
