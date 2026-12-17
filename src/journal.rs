//! The Replace All journal: before Replace All writes a file, the file's
//! original text goes here, so the whole batch can be undone — later too,
//! from Replace History.
//!
//! One folder per batch, holding the originals and a `manifest.json`. Undo
//! restores a file only if it still holds exactly what Replace All wrote (by
//! hash): an edit made since is never overwritten. Batches older than
//! [`KEEP_DAYS`] go, and the oldest go first past [`MAX_BYTES`].

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

pub const KEEP_DAYS: u64 = 7;
pub const MAX_BYTES: u64 = 200 * 1024 * 1024;

/// FNV-1a: a stable 64-bit hash, enough to tell "still what we wrote".
pub fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalFile {
    pub path: String,
    /// The original's file name in the batch folder.
    pub original: String,
    /// Hash of what Replace All wrote, as hex.
    pub written_hash: String,
    /// Matches replaced in it.
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    pub id: String,
    /// Milliseconds since the epoch.
    pub when_ms: i64,
    pub query: String,
    pub replacement: String,
    pub files: Vec<JournalFile>,
    pub undone: bool,
}

impl Batch {
    pub fn replaced(&self) -> usize {
        self.files.iter().map(|f| f.count).sum()
    }
}

/// A batch being written.
pub struct Writer {
    dir: PathBuf,
    batch: Batch,
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Writer {
    /// Start a batch in `root` (made if missing).
    pub fn create(root: &Path, query: &str, replacement: &str) -> Result<Self> {
        let when_ms = now_ms();
        let mut id = format!("{when_ms}");
        let mut n = 1;
        while root.join(&id).exists() {
            n += 1;
            id = format!("{when_ms}-{n}");
        }
        let dir = root.join(&id);
        std::fs::create_dir_all(&dir)?;
        let batch = Batch {
            id,
            when_ms,
            query: query.to_string(),
            replacement: replacement.to_string(),
            files: Vec::new(),
            undone: false,
        };
        Ok(Writer { dir, batch })
    }

    pub fn id(&self) -> &str {
        &self.batch.id
    }

    /// Keep `original` before `path` is overwritten with `written`. Saved to
    /// disk at once, so a crash midway still leaves an undoable record.
    pub fn keep(&mut self, path: &str, original: &[u8], written: &str, count: usize) -> Result<()> {
        let name = format!("{}.orig", self.batch.files.len());
        std::fs::write(self.dir.join(&name), original)?;
        self.batch.files.push(JournalFile {
            path: path.to_string(),
            original: name,
            written_hash: format!("{:016x}", fnv64(written.as_bytes())),
            count,
        });
        self.save()
    }

    fn save(&self) -> Result<()> {
        std::fs::write(self.dir.join("manifest.json"), serde_json::to_vec_pretty(&self.batch)?)?;
        Ok(())
    }

    /// Finish: a batch that wrote nothing leaves no trace.
    pub fn finish(self) -> Result<Option<String>> {
        if self.batch.files.is_empty() {
            let _ = std::fs::remove_dir_all(&self.dir);
            return Ok(None);
        }
        self.save()?;
        Ok(Some(self.batch.id))
    }
}

fn batch_dir(root: &Path, id: &str) -> Result<PathBuf> {
    // An id is digits and dashes: never a path.
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return Err(anyhow!("No such batch"));
    }
    Ok(root.join(id))
}

pub fn load(root: &Path, id: &str) -> Result<Batch> {
    let dir = batch_dir(root, id)?;
    Ok(serde_json::from_slice(&std::fs::read(dir.join("manifest.json"))?)?)
}

/// Every batch kept, newest first.
pub fn list(root: &Path) -> Vec<Batch> {
    let mut out: Vec<Batch> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| std::fs::read(e.path().join("manifest.json")).ok())
                .filter_map(|b| serde_json::from_slice(&b).ok())
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a: &Batch, b: &Batch| b.when_ms.cmp(&a.when_ms));
    out
}

/// What undoing one file came to.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoFile {
    pub path: String,
    pub restored: bool,
    pub reason: Option<String>,
}

/// Undo a batch: each file that still holds what was written gets its original
/// back through `restore` (the caller's checked write). Returns what happened
/// to each file; the batch is marked undone.
pub fn undo(
    root: &Path,
    id: &str,
    mut restore: impl FnMut(&str, &str) -> std::result::Result<(), String>,
) -> Result<Vec<UndoFile>> {
    let dir = batch_dir(root, id)?;
    let mut batch = load(root, id)?;
    if batch.undone {
        return Err(anyhow!("Already undone"));
    }
    let mut out = Vec::new();
    for f in &batch.files {
        let current = match std::fs::read(&f.path) {
            Ok(b) => b,
            Err(e) => {
                out.push(UndoFile { path: f.path.clone(), restored: false, reason: Some(e.to_string()) });
                continue;
            }
        };
        if format!("{:016x}", fnv64(&current)) != f.written_hash {
            out.push(UndoFile {
                path: f.path.clone(),
                restored: false,
                reason: Some("Edited since the replace: left as it is".into()),
            });
            continue;
        }
        let original = std::fs::read(dir.join(&f.original))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .ok_or_else(|| anyhow!("The journal's copy of {} is missing", f.path));
        let result = original.map_err(|e| e.to_string()).and_then(|text| restore(&f.path, &text));
        out.push(match result {
            Ok(()) => UndoFile { path: f.path.clone(), restored: true, reason: None },
            Err(e) => UndoFile { path: f.path.clone(), restored: false, reason: Some(e) },
        });
    }
    batch.undone = true;
    std::fs::write(dir.join("manifest.json"), serde_json::to_vec_pretty(&batch)?)?;
    Ok(out)
}

fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum())
        .unwrap_or(0)
}

/// Drop batches older than [`KEEP_DAYS`], then the oldest while the journal is
/// over [`MAX_BYTES`].
pub fn prune(root: &Path) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    let max_age = Duration::from_secs(KEEP_DAYS * 24 * 3600);
    let mut kept: Vec<(i64, PathBuf, u64)> = Vec::new();
    for e in rd.flatten() {
        let path = e.path();
        if !path.is_dir() {
            continue;
        }
        let when = std::fs::read(path.join("manifest.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Batch>(&b).ok())
            .map(|b| b.when_ms);
        let old = match when {
            Some(ms) => now_ms() - ms > max_age.as_millis() as i64,
            None => e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_none_or(|a| a > max_age),
        };
        if old {
            let _ = std::fs::remove_dir_all(&path);
        } else {
            let size = dir_size(&path);
            kept.push((when.unwrap_or(0), path, size));
        }
    }
    kept.sort_by_key(|k| k.0);
    let mut total: u64 = kept.iter().map(|k| k.2).sum();
    for (_, path, size) in kept {
        if total <= MAX_BYTES {
            break;
        }
        let _ = std::fs::remove_dir_all(&path);
        total -= size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_is_undone_where_files_are_unchanged() {
        let root = tempfile::tempdir().unwrap();
        let files = tempfile::tempdir().unwrap();
        let a = files.path().join("a.txt");
        let b = files.path().join("b.txt");
        std::fs::write(&a, "new a").unwrap();
        std::fs::write(&b, "new b, then edited").unwrap();

        let mut w = Writer::create(root.path(), "old", "new").unwrap();
        w.keep(&a.to_string_lossy(), b"old a", "new a", 1).unwrap();
        w.keep(&b.to_string_lossy(), b"old b", "new b", 1).unwrap();
        let id = w.finish().unwrap().unwrap();

        let listed = list(root.path());
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].replaced(), 2);

        let result = undo(root.path(), &id, |path, text| std::fs::write(path, text).map_err(|e| e.to_string())).unwrap();
        assert!(result[0].restored);
        assert!(!result[1].restored);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "old a");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "new b, then edited");
        assert!(load(root.path(), &id).unwrap().undone);
        assert!(undo(root.path(), &id, |_, _| Ok(())).is_err());
    }

    #[test]
    fn an_empty_batch_leaves_nothing_and_ids_are_not_paths() {
        let root = tempfile::tempdir().unwrap();
        let w = Writer::create(root.path(), "q", "r").unwrap();
        assert!(w.finish().unwrap().is_none());
        assert!(list(root.path()).is_empty());
        assert!(load(root.path(), "../etc").is_err());
    }

    #[test]
    fn fnv_is_stable() {
        assert_eq!(fnv64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
