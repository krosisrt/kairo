//! Backups of unsaved edits (owner, 2026-12-13: "an abrupt quit/exit should not lose data").
//!
//! While a document has unsaved edits, or is untitled, its window's page sends its text here
//! about once a second (lib/backups.svelte.ts). Each is kept as one JSON file in
//! `recovery/unsaved/<window label>/`, written to a temporary name and renamed, so a crash
//! mid-write leaves the previous copy whole. A backup goes when its edits are saved or undone, or
//! when they are given up on purpose (Don't Save on close or quit). After a crash, a kill or a
//! power cut, each window finds its own backups when it opens again and restores them; the main
//! window also adopts those of a window that is no longer in the session.
//!
//! The page names a document by its path, which is only stored and used to pick the file's name
//! (a hash): nothing here opens or writes that path.

use std::path::{Path, PathBuf};

use oculus::config;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::disk::BACKUPS;

/// Where an untitled document came from (lib/documents.svelte.ts `UntitledInfo`) and its name.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct UntitledBackup {
    pub name: String,
    pub note: String,
    pub dir: Option<String>,
}

/// One document's unsaved text.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Backup {
    /// The document's path, or `untitled:<n>/<name>` for an untitled one.
    pub path: String,
    pub text: String,
    /// The file's modification time the edits were made over (null: untitled, or deleted).
    pub mtime: Option<i64>,
    pub untitled: Option<UntitledBackup>,
    /// When the copy was taken (ms since the epoch); set here.
    #[serde(default)]
    pub saved_at: i64,
}

fn unsaved_root() -> Result<PathBuf, String> {
    Ok(config::recovery_dir().map_err(|e| e.to_string())?.join("unsaved"))
}

/// A window's folder. Labels are the app's own (`main`, `main-2`, …), never a path.
fn window_dir(root: &Path, label: &str) -> Result<PathBuf, String> {
    if !crate::windows::is_main(label) || label.contains(['/', '\\', '.']) {
        return Err(format!("not a document window: {label}"));
    }
    Ok(root.join(label))
}

/// The file for `path`: a hash of it, so any path (or an untitled name) makes a safe name.
fn file_name(path: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    format!("{:016x}.json", h.finish())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Keep `backup` for the window whose folder is `dir`, replacing the previous copy whole.
pub fn write(dir: &Path, mut backup: Backup) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    backup.saved_at = now_ms();
    let json = serde_json::to_vec(&backup).map_err(|e| e.to_string())?;
    let target = dir.join(file_name(&backup.path));
    let tmp = target.with_extension("json.tmp");
    {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        // Only the user reads what they were typing.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
        f.write_all(&json).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())
}

pub fn drop_one(dir: &Path, path: &str) {
    let _ = std::fs::remove_file(dir.join(file_name(path)));
}

pub fn drop_all(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

/// The backups in `dir`, oldest first. Unreadable files (a crash before the rename leaves only a
/// `.tmp`, which is skipped) are left alone.
pub fn list(dir: &Path) -> Vec<Backup> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Backup> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| std::fs::read(&p).ok())
        .filter_map(|b| serde_json::from_slice::<Backup>(&b).ok())
        .collect();
    out.sort_by_key(|b| b.saved_at);
    out
}

/// Move the backups of windows not in `labels` (closed in a crash and not reopened) into `into`,
/// so the main window restores them. A newer copy of the same document already there wins.
pub fn adopt_orphans(root: &Path, labels: &[String], into: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for e in entries.filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().into_owned();
        if labels.iter().any(|l| *l == name) || !e.path().is_dir() {
            continue;
        }
        let _ = std::fs::create_dir_all(into);
        for b in list(&e.path()) {
            let existing = into.join(file_name(&b.path));
            let newer = list_one(&existing).is_some_and(|x| x.saved_at >= b.saved_at);
            if !newer {
                let _ = write(into, b);
            }
        }
        drop_all(&e.path());
    }
}

fn list_one(file: &Path) -> Option<Backup> {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

// ── Commands: each acts on the calling window's own folder ──────────────────

#[tauri::command]
pub async fn backup_write(backup: Backup, window: WebviewWindow) -> Result<(), String> {
    BACKUPS.write(move || write(&window_dir(&unsaved_root()?, window.label())?, backup)).await
}

#[tauri::command]
pub async fn backup_drop(path: String, window: WebviewWindow) -> Result<(), String> {
    BACKUPS
        .write(move || {
            drop_one(&window_dir(&unsaved_root()?, window.label())?, &path);
            Ok(())
        })
        .await
}

/// Every backup of this window: its unsaved edits were given up on purpose (Don't Save).
#[tauri::command]
pub async fn backup_drop_all(window: WebviewWindow) -> Result<(), String> {
    BACKUPS
        .write(move || {
            drop_all(&window_dir(&unsaved_root()?, window.label())?);
            Ok(())
        })
        .await
}

/// This window's backups, to restore as it opens. The main window first takes in those of
/// windows that are no longer in the session.
#[tauri::command]
pub async fn backup_list(window: WebviewWindow, app: AppHandle) -> Result<Vec<Backup>, String> {
    BACKUPS
        .write(move || {
            let root = unsaved_root()?;
            let dir = window_dir(&root, window.label())?;
            if window.label() == "main" {
                let labels = app.state::<crate::windows::Session>().labels();
                adopt_orphans(&root, &labels, &dir);
            }
            Ok(list(&dir))
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backup(path: &str, text: &str) -> Backup {
        Backup { path: path.into(), text: text.into(), mtime: Some(1), untitled: None, saved_at: 0 }
    }

    #[test]
    fn write_replaces_and_lists() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("main");
        write(&dir, backup("/r/a.md", "one")).unwrap();
        write(&dir, backup("/r/a.md", "two")).unwrap();
        write(&dir, backup("untitled:3/x.txt", "draft")).unwrap();
        let got = list(&dir);
        assert_eq!(got.len(), 2);
        assert!(got.iter().any(|b| b.path == "/r/a.md" && b.text == "two"));
        assert!(got.iter().all(|b| b.saved_at > 0));
        // No temporary file is left behind.
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| e.unwrap().path().extension().unwrap() == "json"));
    }

    #[test]
    fn drop_one_and_all() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("main");
        write(&dir, backup("/r/a.md", "x")).unwrap();
        write(&dir, backup("/r/b.md", "y")).unwrap();
        drop_one(&dir, "/r/a.md");
        assert_eq!(list(&dir).iter().map(|b| b.path.as_str()).collect::<Vec<_>>(), vec!["/r/b.md"]);
        drop_all(&dir);
        assert!(list(&dir).is_empty());
    }

    #[test]
    fn a_half_written_copy_is_skipped_and_the_whole_one_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("main");
        write(&dir, backup("/r/a.md", "whole")).unwrap();
        std::fs::write(dir.join(format!("{}.tmp", file_name("/r/a.md"))), b"{\"path\":").unwrap();
        std::fs::write(dir.join("garbage.json"), b"not json").unwrap();
        let got = list(&dir);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].text, "whole");
    }

    #[test]
    fn the_main_window_adopts_a_closed_windows_backups() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("main-3"), backup("/r/gone-window.md", "orphan")).unwrap();
        write(&root.join("main-2"), backup("/r/open-window.md", "kept")).unwrap();
        let labels = vec!["main".to_string(), "main-2".to_string()];
        adopt_orphans(root, &labels, &root.join("main"));
        assert_eq!(list(&root.join("main"))[0].text, "orphan");
        assert!(!root.join("main-3").exists());
        assert_eq!(list(&root.join("main-2"))[0].text, "kept");
    }

    #[test]
    fn only_document_windows_have_a_folder() {
        let root = Path::new("/x");
        assert!(window_dir(root, "main").is_ok());
        assert!(window_dir(root, "main-2").is_ok());
        assert!(window_dir(root, "settings").is_err());
        assert!(window_dir(root, "main-/../../etc").is_err());
    }

    #[test]
    fn file_names_are_hashes() {
        let n = file_name("/a/../../etc/passwd");
        assert!(n.ends_with(".json") && !n.contains('/'));
        assert_ne!(file_name("/r/a.md"), file_name("/r/b.md"));
    }
}
