//! Which filesystem paths the webview may touch.
//!
//! Every file command passes its path argument through [`PathPolicy`], so a
//! compromised page (script smuggled in through a rendered document, say) can
//! only reach what the user already chose to work with: the indexed folders,
//! plus files and folders granted by picking them in a native dialog or by
//! dropping them onto a window, and files another app handed Kairo to view
//! (granted for reading only, OCU-37). Paths are canonicalized before the
//! check, so `..` segments and symlinks can't walk out of an allowed tree.

use std::path::{Component, Path, PathBuf};
use std::sync::RwLock;

/// Grants kept in `config.toml`; the oldest are dropped past this.
const MAX_GRANTS: usize = 1000;

#[derive(Clone)]
struct Grant {
    path: PathBuf,
    is_dir: bool,
    /// A file another app handed Kairo (Finder's Open With, Skein's Open Logs
    /// in Kairo): it may be read, never written.
    read_only: bool,
}

#[derive(Default)]
pub struct PathPolicy {
    /// Canonical indexed folders.
    roots: RwLock<Vec<PathBuf>>,
    /// Canonical granted files and folders, most recent last.
    grants: RwLock<Vec<Grant>>,
}

fn denied(path: &Path) -> String {
    format!("Access denied: {} is outside the indexed folders", path.display())
}

/// Canonicalize the parent and re-attach the final component unresolved.
///
/// Used where the operation targets the entry itself rather than what it may
/// point at (rename, delete): a symlink must be renamed or removed as a link,
/// not have its target touched.
fn canonical_parent_join(raw: &Path) -> Result<PathBuf, String> {
    let name = match raw.components().next_back() {
        Some(Component::Normal(n)) => n.to_owned(),
        _ => return Err(format!("Invalid path: {}", raw.display())),
    };
    let parent = raw.parent().ok_or_else(|| format!("Invalid path: {}", raw.display()))?;
    let parent = parent.canonicalize().map_err(|e| format!("{}: {e}", parent.display()))?;
    Ok(parent.join(name))
}

/// Resolve a path that may not exist yet: canonicalize its deepest existing
/// ancestor and append the rest, which must be plain names (no `..`, no `.`).
fn canonical_new(raw: &Path) -> Result<PathBuf, String> {
    if !raw.is_absolute() {
        return Err(format!("Expected an absolute path: {}", raw.display()));
    }
    let mut existing = raw;
    let mut rest: Vec<&std::ffi::OsStr> = Vec::new();
    while !existing.exists() {
        // A dangling symlink "doesn't exist", but creating or writing it would
        // follow the link and make its target, wherever that is.
        if existing.symlink_metadata().is_ok() {
            return Err(format!("{} is a link to a missing target", existing.display()));
        }
        match existing.components().next_back() {
            Some(Component::Normal(n)) => rest.push(n),
            _ => return Err(format!("Invalid path: {}", raw.display())),
        }
        existing = existing.parent().ok_or_else(|| format!("Invalid path: {}", raw.display()))?;
    }
    let mut out = existing.canonicalize().map_err(|e| format!("{}: {e}", existing.display()))?;
    for n in rest.into_iter().rev() {
        out.push(n);
    }
    Ok(out)
}

impl PathPolicy {
    pub fn new(roots: Vec<String>, granted: &[String]) -> Self {
        let policy = PathPolicy::default();
        for r in roots {
            policy.add_root(Path::new(&r));
        }
        let mut grants = Vec::new();
        for g in granted {
            // Silently drop grants whose target is gone.
            if let Ok(meta) = std::fs::metadata(g) {
                if let Ok(path) = Path::new(g).canonicalize() {
                    grants.push(Grant { path, is_dir: meta.is_dir(), read_only: false });
                }
            }
        }
        *policy.grants.write().unwrap() = grants;
        policy
    }

    /// The files granted for reading only, as `read_granted_paths` gave them
    /// (config.toml). A file gone since, or no longer a file, is dropped.
    pub fn with_read_grants(self, granted: &[String]) -> Self {
        for g in granted {
            self.grant_read(Path::new(g));
        }
        self
    }

    pub fn add_root(&self, root: &Path) {
        // An unmounted volume can't be canonicalized; keep it as stored so it
        // still matches when it comes back.
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let mut roots = self.roots.write().unwrap();
        if !roots.contains(&root) {
            roots.push(root);
        }
    }

    pub fn remove_root(&self, root: &Path) {
        let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        self.roots.write().unwrap().retain(|r| r != &canon && r != root);
    }

    /// The indexed folders, canonical.
    pub fn roots(&self) -> Vec<PathBuf> {
        self.roots.read().unwrap().clone()
    }

    pub fn is_root(&self, path: &Path) -> bool {
        self.roots.read().unwrap().iter().any(|r| r == path)
    }

    /// Grant access to a file or folder the user chose. Returns false when the
    /// path doesn't exist or was already the most recent grant.
    pub fn grant(&self, path: &Path) -> bool {
        let Ok(meta) = std::fs::metadata(path) else { return false };
        let Ok(path) = path.canonicalize() else { return false };
        self.push(Grant { path, is_dir: meta.is_dir(), read_only: false })
    }

    /// Grant a file for reading only: one another app handed Kairo to view
    /// (OCU-37). A file Kairo may already write (in an indexed or granted
    /// folder, or granted whole) keeps that. Returns false when nothing changed.
    pub fn grant_read(&self, path: &Path) -> bool {
        if !path.is_file() {
            return false;
        }
        let Ok(path) = path.canonicalize() else { return false };
        if self.writable(&path) {
            return false;
        }
        self.push(Grant { path, is_dir: false, read_only: true })
    }

    /// Make `grant` the most recent one, replacing any earlier grant of its path.
    fn push(&self, grant: Grant) -> bool {
        let mut grants = self.grants.write().unwrap();
        if grants.last().is_some_and(|g| g.path == grant.path && g.read_only == grant.read_only) {
            return false;
        }
        grants.retain(|g| g.path != grant.path);
        grants.push(grant);
        let excess = grants.len().saturating_sub(MAX_GRANTS);
        grants.drain(..excess);
        true
    }

    fn paths_where(&self, read_only: bool) -> Vec<String> {
        self.grants
            .read()
            .unwrap()
            .iter()
            .filter(|g| g.read_only == read_only)
            .map(|g| g.path.to_string_lossy().into_owned())
            .collect()
    }

    /// The grant list in the form persisted to `config.toml`.
    pub fn granted_paths(&self) -> Vec<String> {
        self.paths_where(false)
    }

    /// The files granted for reading only, as persisted to `config.toml`.
    pub fn read_granted_paths(&self) -> Vec<String> {
        self.paths_where(true)
    }

    fn in_root(&self, p: &Path) -> bool {
        self.roots.read().unwrap().iter().any(|r| p.starts_with(r))
    }

    /// Strictly below an indexed folder (the folder itself excluded).
    fn below_root(&self, p: &Path) -> bool {
        self.roots.read().unwrap().iter().any(|r| p != r && p.starts_with(r))
    }

    fn in_granted_dir(&self, p: &Path) -> bool {
        self.grants.read().unwrap().iter().any(|g| g.is_dir && p.starts_with(&g.path))
    }

    fn is_granted_file(&self, p: &Path) -> bool {
        self.grants.read().unwrap().iter().any(|g| !g.is_dir && g.path == p)
    }

    /// Granted whole, not for reading only.
    fn is_writable_file(&self, p: &Path) -> bool {
        self.grants.read().unwrap().iter().any(|g| !g.is_dir && !g.read_only && g.path == p)
    }

    fn readable(&self, p: &Path) -> bool {
        self.in_root(p) || self.in_granted_dir(p) || self.is_granted_file(p)
    }

    fn writable(&self, p: &Path) -> bool {
        self.in_root(p) || self.in_granted_dir(p) || self.is_writable_file(p)
    }

    /// Whether `p` (canonical) may be read but not written: a file another app
    /// handed Kairo to view, and nothing else lets Kairo change.
    pub fn read_only(&self, p: &Path) -> bool {
        self.readable(p) && !self.writable(p)
    }

    /// Whether `p` (canonical) is in an indexed folder.
    pub fn indexed(&self, p: &Path) -> bool {
        self.in_root(p)
    }

    /// The indexed folder that holds `p` (canonical), if any: the innermost
    /// one when folders nest.
    pub fn root_of(&self, p: &Path) -> Option<PathBuf> {
        self.roots
            .read()
            .unwrap()
            .iter()
            .filter(|r| p.starts_with(r))
            .max_by_key(|r| r.components().count())
            .cloned()
    }

    /// Whether `p` (canonical) is already reachable without a new grant.
    pub fn covers(&self, p: &Path) -> bool {
        self.readable(p)
    }

    /// An existing regular file the webview may read. Rejects devices, FIFOs
    /// and directories, which would otherwise block or never finish.
    pub fn check_read(&self, raw: &str) -> Result<PathBuf, String> {
        let p = Path::new(raw).canonicalize().map_err(|e| format!("{raw}: {e}"))?;
        if !p.is_file() {
            return Err(format!("Not a regular file: {raw}"));
        }
        if !self.readable(&p) {
            return Err(denied(&p));
        }
        Ok(p)
    }

    /// As [`check_read`](Self::check_read), for a file about to be opened here: not one a database
    /// tab has open, as closing it would drop SQLite's locks on it (`oculus::database_file`).
    pub fn check_contents(&self, raw: &str) -> Result<PathBuf, String> {
        let p = self.check_read(raw)?;
        if oculus::database_file::in_use(&p) {
            return Err(format!("{} is open as a database", p.display()));
        }
        Ok(p)
    }

    /// A file to write: an existing regular file that is readable, or a new
    /// entry inside an indexed or granted folder.
    pub fn check_write(&self, raw: &str) -> Result<PathBuf, String> {
        if Path::new(raw).exists() {
            let p = self.check_contents(raw)?;
            if !self.writable(&p) {
                return Err(format!("{} was opened for reading only", p.display()));
            }
            return Ok(p);
        }
        self.check_create(raw)
    }

    /// A new entry inside an indexed or granted folder. Missing parent folders
    /// are allowed (the caller may create them) as long as they'd sit inside one.
    /// A granted file that was deleted may be created again in its old place.
    pub fn check_create(&self, raw: &str) -> Result<PathBuf, String> {
        let p = canonical_new(Path::new(raw))?;
        // Inside a granted folder, but not the folder itself.
        let in_granted = self.in_granted_dir(&p) && !self.is_granted_dir(&p);
        if !(self.below_root(&p) || in_granted || self.is_writable_file(&p)) {
            return Err(denied(&p));
        }
        Ok(p)
    }

    fn is_granted_dir(&self, p: &Path) -> bool {
        self.grants.read().unwrap().iter().any(|g| g.is_dir && g.path == p)
    }

    /// An existing file or folder to rename or delete. Only entries strictly
    /// inside an indexed folder qualify, never the indexed folder itself.
    pub fn check_modify(&self, raw: &str) -> Result<PathBuf, String> {
        let p = canonical_parent_join(Path::new(raw))?;
        if std::fs::symlink_metadata(&p).is_err() {
            return Err(format!("No such file or folder: {raw}"));
        }
        if !self.below_root(&p) {
            return Err(denied(&p));
        }
        Ok(p)
    }

    /// The destination of a rename or copy: a new entry inside an indexed folder.
    pub fn check_destination(&self, raw: &str) -> Result<PathBuf, String> {
        let p = canonical_new(Path::new(raw))?;
        if p.exists() {
            return Err(format!("{raw} already exists"));
        }
        if !self.below_root(&p) {
            return Err(denied(&p));
        }
        Ok(p)
    }

    /// A folder the webview asks to index: it must already be indexed, or have
    /// just been picked by the user in a dialog.
    pub fn check_index_folder(&self, raw: &str) -> Result<PathBuf, String> {
        let p = Path::new(raw).canonicalize().map_err(|e| format!("{raw}: {e}"))?;
        if !p.is_dir() {
            return Err(format!("Not a folder: {raw}"));
        }
        if !(self.is_root(&p) || self.is_granted_dir(&p)) {
            return Err(format!(
                "Access denied: choose {} with the folder picker to index it",
                p.display()
            ));
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let root = base.join("notes");
        let outside = base.join("secret");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(root.join("a.md"), "a").unwrap();
        std::fs::write(outside.join("key.txt"), "k").unwrap();
        // A sibling whose name shares the root's prefix must not count as inside it.
        std::fs::create_dir_all(base.join("notes-archive")).unwrap();
        std::fs::write(base.join("notes-archive/b.md"), "b").unwrap();
        (tmp, root, outside)
    }

    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[cfg(unix)]
    #[test]
    fn dangling_symlink_cannot_be_written_or_copied_onto() {
        let (_t, root, outside) = setup();
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        let target = outside.join("created-by-link.txt");
        let link = root.join("x.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(pol.check_write(&s(&link)).is_err());
        assert!(pol.check_create(&s(&link)).is_err());
        assert!(pol.check_destination(&s(&link)).is_err());
        // A link to a missing folder, with the new file below it.
        let dir_link = root.join("d");
        std::os::unix::fs::symlink(outside.join("nowhere"), &dir_link).unwrap();
        assert!(pol.check_create(&s(&dir_link.join("new.md"))).is_err());
        assert!(!target.exists());
    }

    #[test]
    fn reads_inside_roots_only() {
        let (_t, root, outside) = setup();
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        assert!(pol.check_read(&s(&root.join("a.md"))).is_ok());
        assert!(pol.check_read(&s(&outside.join("key.txt"))).is_err());
        assert!(pol.check_read(&s(&root.join("../secret/key.txt"))).is_err());
        let sibling = root.parent().unwrap().join("notes-archive/b.md");
        assert!(pol.check_read(&s(&sibling)).is_err());
    }

    #[test]
    fn rejects_non_regular_files() {
        let (_t, root, _) = setup();
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        assert!(pol.check_read(&s(&root.join("sub"))).is_err());
        assert!(pol.check_read("/dev/zero").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_out_of_root_is_denied() {
        let (_t, root, outside) = setup();
        std::os::unix::fs::symlink(outside.join("key.txt"), root.join("link.txt")).unwrap();
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        assert!(pol.check_read(&s(&root.join("link.txt"))).is_err());
        // Deleting the link itself is fine: it lives inside the root.
        assert_eq!(pol.check_modify(&s(&root.join("link.txt"))).unwrap(), root.join("link.txt"));
    }

    #[test]
    fn grants_extend_access() {
        let (_t, root, outside) = setup();
        let key = outside.join("key.txt");
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        assert!(pol.grant(&key));
        assert!(pol.check_read(&s(&key)).is_ok());
        assert!(pol.check_write(&s(&key)).is_ok());
        // A granted file doesn't open up its folder.
        assert!(pol.check_create(&s(&outside.join("new.txt"))).is_err());
        assert!(pol.grant(&outside));
        assert!(pol.check_create(&s(&outside.join("deeper/new.txt"))).is_ok());
        // A granted file that gets deleted can be saved back into place.
        std::fs::remove_file(&key).unwrap();
        assert!(pol.check_write(&s(&key)).is_ok());
        std::fs::write(&key, "k").unwrap();
        // Grants survive a round trip through config.toml.
        let again = PathPolicy::new(vec![s(&root)], &pol.granted_paths());
        assert!(again.check_read(&s(&key)).is_ok());
    }

    #[test]
    fn read_grants_read_but_never_write() {
        let (_t, root, outside) = setup();
        let key = outside.join("key.txt");
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        assert!(pol.grant_read(&key));
        assert!(!pol.grant_read(&key), "already the latest");
        assert!(pol.check_read(&s(&key)).is_ok());
        assert!(pol.read_only(&key));
        assert!(pol.check_write(&s(&key)).is_err());
        assert!(pol.check_modify(&s(&key)).is_err());
        assert!(pol.check_create(&s(&outside.join("new.txt"))).is_err());
        // Deleted, it can't be created again in its place either.
        std::fs::remove_file(&key).unwrap();
        assert!(pol.check_write(&s(&key)).is_err());
        std::fs::write(&key, "k").unwrap();
        // Only files: a folder handed over is not granted.
        assert!(!pol.grant_read(&outside));
        assert!(pol.check_read(&s(&outside.join("other.txt"))).is_err());
        // Kept apart from the grants that write, through config.toml.
        assert!(pol.granted_paths().is_empty());
        let again = PathPolicy::new(vec![s(&root)], &pol.granted_paths()).with_read_grants(&pol.read_granted_paths());
        assert!(again.check_read(&s(&key)).is_ok());
        assert!(again.check_write(&s(&key)).is_err());
    }

    #[test]
    fn a_read_grant_never_takes_away_writing() {
        let (_t, root, outside) = setup();
        let key = outside.join("key.txt");
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        // In an indexed folder: nothing to grant, still writable.
        assert!(!pol.grant_read(&root.join("a.md")));
        assert!(!pol.read_only(&root.join("a.md")));
        // Dropped (granted whole), then handed over: still writable.
        assert!(pol.grant(&key));
        assert!(!pol.grant_read(&key));
        assert!(pol.check_write(&s(&key)).is_ok());
        // Handed over, then dropped: writable from then on.
        let other = outside.join("other.txt");
        std::fs::write(&other, "o").unwrap();
        assert!(pol.grant_read(&other));
        assert!(pol.grant(&other));
        assert!(pol.check_write(&s(&other)).is_ok());
        assert!(pol.read_granted_paths().is_empty());
    }

    #[test]
    fn modify_and_create_stay_below_roots() {
        let (_t, root, outside) = setup();
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        assert!(pol.check_modify(&s(&root)).is_err(), "the root itself");
        assert!(pol.check_modify(&s(&root.join("a.md"))).is_ok());
        assert!(pol.check_modify(&s(&outside.join("key.txt"))).is_err());
        assert!(pol.check_create(&s(&root.join("new/dir/x.md"))).is_ok());
        assert!(pol.check_create(&s(&root.join("sub/../../secret/x.md"))).is_err());
        assert!(pol.check_destination(&s(&root.join("a.md"))).is_err(), "exists");
        assert!(pol.check_destination(&s(&outside.join("x.md"))).is_err());
    }

    #[test]
    fn index_folder_needs_a_pick() {
        let (_t, root, outside) = setup();
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        assert!(pol.check_index_folder(&s(&root)).is_ok());
        assert!(pol.check_index_folder(&s(&outside)).is_err());
        pol.grant(&outside);
        assert!(pol.check_index_folder(&s(&outside)).is_ok());
    }

    #[test]
    fn root_of_finds_the_holding_folder() {
        let (_t, root, outside) = setup();
        let pol = PathPolicy::new(vec![s(&root)], &[]);
        assert_eq!(pol.root_of(&root), Some(root.clone()));
        assert_eq!(pol.root_of(&root.join("sub")), Some(root.clone()));
        assert_eq!(pol.root_of(&outside), None);
        let sibling = root.parent().unwrap().join("notes-archive");
        assert_eq!(pol.root_of(&sibling), None);
        // Nested folders: the innermost wins.
        pol.add_root(&root.join("sub"));
        assert_eq!(pol.root_of(&root.join("sub")), Some(root.join("sub")));
    }
}
