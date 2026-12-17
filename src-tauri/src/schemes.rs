//! The user's own colour schemes (theme-kit DESIGN T4, TK5) and themes (TK12, the whole look in
//! one file, as Skein's): one TOML file each in the schemes or themes folder next to the config.
//! The page reads and writes them as text; what a scheme or a theme is, and whether a file is
//! one, is theme-kit's business (`readScheme`, `importSchemes`, `readTheme`).

use oculus::config;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::WebviewWindow;

/// A scheme file is a few hundred bytes, a theme with its embedded schemes a few kilobytes;
/// anything much larger is not one.
const MAX_SCHEME_BYTES: u64 = 64 * 1024;
/// A file offered for import may be a whole Windows Terminal `settings.json`.
const MAX_IMPORT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_SCHEMES: usize = 500;

#[derive(Serialize)]
pub struct SchemeFile {
    /// The file name without `.toml`.
    id: String,
    text: String,
}

#[derive(Serialize)]
pub struct PickedFile {
    name: String,
    text: String,
}

/// An id is a file name the page chose: lower-case letters, digits and `-` only, so it can
/// never name a path.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

fn scheme_path(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err(format!("not a scheme name: {id:?}"));
    }
    Ok(dir.join(format!("{id}.toml")))
}

fn list_in(dir: &Path) -> Vec<SchemeFile> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<SchemeFile> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("toml") {
                return None;
            }
            let id = path.file_stem()?.to_str()?.to_string();
            let meta = e.metadata().ok()?;
            if !valid_id(&id) || !meta.is_file() || meta.len() > MAX_SCHEME_BYTES {
                return None;
            }
            let text = std::fs::read_to_string(&path).ok()?;
            Some(SchemeFile { id, text })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.truncate(MAX_SCHEMES);
    out
}

fn save_in(dir: &Path, id: &str, text: &str) -> Result<(), String> {
    let path = scheme_path(dir, id)?;
    if text.len() as u64 > MAX_SCHEME_BYTES {
        return Err("the file is too large".into());
    }
    // Written beside the file, then renamed over it: a crash leaves the old scheme or the new.
    let tmp = dir.join(format!(".{id}.toml.tmp"));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

fn delete_in(dir: &Path, id: &str) -> Result<(), String> {
    match std::fs::remove_file(scheme_path(dir, id)?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn dir() -> Result<PathBuf, String> {
    config::schemes_dir().map_err(|e| e.to_string())
}

/// Every scheme file in the folder, by name. Files that are not schemes are the page's to refuse.
#[tauri::command]
pub fn schemes_list() -> Result<Vec<SchemeFile>, String> {
    Ok(list_in(&dir()?))
}

#[tauri::command]
pub fn scheme_save(id: String, text: String) -> Result<(), String> {
    save_in(&dir()?, &id, &text)
}

#[tauri::command]
pub fn scheme_delete(id: String) -> Result<(), String> {
    delete_in(&dir()?, &id)
}

/// Import: the user picks a file, and its name and text go to the page. Nothing else of the
/// disk is opened by this: no folder is granted, and the file is only read, once.
fn pick_text_file(window: &WebviewWindow, title: &str, what: &str) -> Result<Option<PickedFile>, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = window.dialog().file().set_parent(window).set_title(title).blocking_pick_file();
    let Some(picked) = picked else { return Ok(None) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("that is not a file".into());
    }
    if meta.len() > MAX_IMPORT_BYTES {
        return Err(format!("that file is too large to be {what}"));
    }
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "that file is not text".to_string())?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Some(PickedFile { name, text }))
}

#[tauri::command]
pub async fn scheme_pick_file(window: WebviewWindow) -> Result<Option<PickedFile>, String> {
    pick_text_file(&window, "Import a colour scheme", "a colour scheme")
}

// ── Themes (theme-kit TK12, Kairo OCU-38): the same folder logic, in themes/ ────────────────

fn themes_dir() -> Result<PathBuf, String> {
    config::themes_dir().map_err(|e| e.to_string())
}

/// Every theme file in the folder, by name. Files that are not themes are the page's to refuse.
#[tauri::command]
pub fn themes_list() -> Result<Vec<SchemeFile>, String> {
    Ok(list_in(&themes_dir()?))
}

#[tauri::command]
pub fn theme_save(id: String, text: String) -> Result<(), String> {
    save_in(&themes_dir()?, &id, &text)
}

#[tauri::command]
pub fn theme_delete(id: String) -> Result<(), String> {
    delete_in(&themes_dir()?, &id)
}

#[tauri::command]
pub async fn theme_pick_file(window: WebviewWindow) -> Result<Option<PickedFile>, String> {
    pick_text_file(&window, "Import a theme", "a theme")
}

/// Export…: the Save panel, suggesting `<id>.toml`; `text` is written where the user says.
/// False when cancelled.
fn export_text(window: &WebviewWindow, id: &str, text: String, what: &str, filter: &str) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    if !valid_id(id) {
        return Err(format!("not a {what} name: {id:?}"));
    }
    if text.len() as u64 > MAX_SCHEME_BYTES {
        return Err("the file is too large".into());
    }
    let chosen = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title(format!("Export a {what}"))
        .set_file_name(format!("{id}.toml"))
        .add_filter(filter, &["toml"])
        .blocking_save_file();
    let Some(chosen) = chosen else { return Ok(false) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Themes › Export…: a theme's file, where the user says.
#[tauri::command]
pub async fn theme_export(window: WebviewWindow, id: String, text: String) -> Result<bool, String> {
    export_text(&window, &id, text, "theme", "Theme")
}

/// Colours › Your schemes › Export… (OCU-36, as Skein's): the colours shown, as a scheme file.
#[tauri::command]
pub async fn scheme_export(window: WebviewWindow, id: String, text: String) -> Result<bool, String> {
    export_text(&window, &id, text, "colour scheme", "Colour scheme")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_can_never_name_a_path() {
        for ok in ["nord", "my-dracula-2", "a"] {
            assert!(valid_id(ok), "{ok}");
        }
        for bad in ["", "../x", "a/b", "a.b", "Nord", "-x", "a b", ".hidden"] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert!(!valid_id(&"x".repeat(65)));
    }

    #[test]
    fn saves_lists_and_deletes_in_its_folder_only() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        save_in(dir, "nord", "name = \"Nord\"\n").unwrap();
        save_in(dir, "a-first", "x = 1\n").unwrap();
        save_in(dir, "nord", "name = \"Nord 2\"\n").unwrap();
        assert!(save_in(dir, "../escape", "x").is_err());
        assert!(save_in(dir, "big", &"x".repeat(70_000)).is_err());
        // Not schemes: another extension, a name the page could not have chosen, a folder.
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        std::fs::write(dir.join("Not An Id.toml"), "x").unwrap();
        std::fs::create_dir(dir.join("folder.toml")).unwrap();

        let list = list_in(dir);
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["a-first", "nord"]);
        assert_eq!(list[1].text, "name = \"Nord 2\"\n");
        assert!(!dir.join(".nord.toml.tmp").exists());

        delete_in(dir, "nord").unwrap();
        delete_in(dir, "nord").unwrap(); // already gone: fine
        assert!(delete_in(dir, "../notes").is_err());
        assert_eq!(list_in(dir).len(), 1);
        assert!(dir.join("notes.txt").exists());
    }
}
