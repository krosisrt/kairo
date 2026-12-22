//! The newest files, for the sidebar's Recent section: by creation date, so a
//! document just written or downloaded is at hand (a changed one is not new).
//!
//! A git checkout writes its files anew and would fill the list, so files in
//! repositories are left out unless asked for. Creation dates are read from the
//! disk, not kept in the index.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RecentFile {
    pub path: String,
    pub file_kind: String,
    /// Milliseconds since 1970.
    pub created: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Recent {
    pub files: Vec<RecentFile>,
    /// The asked folders that hold no indexed file, as they were given.
    pub empty: Vec<String>,
}

/// The home folder `~` stands for.
pub fn home() -> Option<PathBuf> {
    dirs::home_dir()
}

/// `~` and `~/…` as the home folder; links resolved, as the index stores paths.
fn resolve(folder: &str, home: Option<&Path>) -> Option<PathBuf> {
    let path = match (folder.strip_prefix('~'), home) {
        (Some(""), Some(h)) => h.to_path_buf(),
        (Some(rest), Some(h)) if rest.starts_with('/') => h.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(folder),
    };
    path.is_absolute().then(|| path.canonicalize().ok()).flatten()
}

/// Whether `dir` is in a git repository that starts below `root`. The folder
/// that was asked for may itself be in one: it was chosen.
fn in_repo(dir: &Path, root: &Path, known: &mut HashMap<PathBuf, bool>) -> bool {
    if dir == root || !dir.starts_with(root) {
        return false;
    }
    if let Some(&k) = known.get(dir) {
        return k;
    }
    // A file in a worktree or a submodule, a folder elsewhere.
    let found = dir.join(".git").exists() || dir.parent().is_some_and(|up| in_repo(up, root, known));
    known.insert(dir.to_path_buf(), found);
    found
}

/// When the file was created; its last change where the disk doesn't keep that.
fn created_ms(path: &str) -> Option<i64> {
    let meta = std::fs::metadata(path).ok()?;
    let time = meta.created().or_else(|_| meta.modified()).ok()?;
    Some(time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64))
}

/// The `limit` newest indexed files in `folders`, newest first.
pub fn newest(
    conn: &Connection,
    folders: &[String],
    home: Option<&Path>,
    include_repos: bool,
    limit: usize,
) -> Result<Recent> {
    let mut out = Recent::default();
    let mut seen = HashSet::new();
    let mut stmt =
        conn.prepare_cached("SELECT path, file_kind FROM files WHERE path >= ?1 || '/' AND path < ?1 || '0'")?;
    for folder in folders {
        let mut any = false;
        if let Some(root) = resolve(folder, home) {
            let mut known = HashMap::new();
            // "/" itself: every path starts with it, and "//" would match none.
            let prefix = root.to_string_lossy().trim_end_matches('/').to_string();
            let mut rows = stmt.query([&prefix])?;
            while let Some(row) = rows.next()? {
                any = true;
                let path: String = row.get(0)?;
                let dir = Path::new(&path).parent().unwrap_or(&root);
                if seen.contains(&path) || (!include_repos && in_repo(dir, &root, &mut known)) {
                    continue;
                }
                if let Some(created) = created_ms(&path) {
                    out.files.push(RecentFile { path: path.clone(), file_kind: row.get(1)?, created });
                    seen.insert(path);
                }
            }
        }
        if !any {
            out.empty.push(folder.clone());
        }
    }
    out.files.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.path.cmp(&b.path)));
    out.files.truncate(limit);
    Ok(out)
}
