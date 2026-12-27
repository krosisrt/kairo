use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// Files larger than this threshold will not be fully indexed into FTS5.
/// Instead, their metadata is stored and they are searched via on-demand streaming.
pub const DEFAULT_LOG_THRESHOLD_BYTES: u64 = 10 * 1024 * 1024; // 10 MB

/// Maximum tail size to scan during streaming search of large log files.
pub const STREAM_TAIL_BYTES: u64 = 20 * 1024 * 1024; // 20 MB

/// Default file extensions that are eligible for indexing.
/// Users can override this list via `config.toml` / the Settings → Files pane.
pub const ALLOWED_EXTENSIONS: &[&str] = &[
    "txt", "log", "md", "json", "jsonl", "ndjson", "yaml", "yml", "csv", "tsv", "conf", "ini",
    // Excel, read-only (src/workbook.rs)
    "xlsx", "xlsm",
    // SQLite files, listed and never indexed (src/database_file.rs)
    "db", "sqlite", "sqlite3", "db3",
    // Diagram sources rendered in-app (PlantUML via @plantuml/core, Mermaid via mermaid)
    "puml", "plantuml", "iuml", "mmd", "mermaid",
];

/// Defaults added after lists were first saved: (revision, extension, the one it goes with). A
/// saved `allowed_extensions` holds every type, so it would never get them (`with_new_extensions`).
const ADDED_EXTENSIONS: &[(u32, &str, &str)] = &[
    (1, "tsv", "csv"), (1, "jsonl", "json"), (1, "ndjson", "json"),
    (2, "xlsx", "csv"), (2, "xlsm", "csv"),
    (3, "db", "csv"), (3, "sqlite", "csv"), (3, "sqlite3", "csv"), (3, "db3", "csv"),
];
/// The newest revision in `ADDED_EXTENSIONS`.
const EXTENSIONS_REVISION: u32 = 3;

/// The default allowed-extension list as owned `String`s (for `AppConfig::default`).
fn default_extensions() -> Vec<String> {
    ALLOWED_EXTENSIONS.iter().map(|s| s.to_string()).collect()
}

/// Directory names always skipped during traversal, on top of any .gitignore
/// rules and the user's own `ignore_patterns`. These are build output, VCS
/// metadata, and dependency trees that are never worth indexing and that
/// otherwise generate constant watcher churn (e.g. a `cargo build` rewriting
/// thousands of files under `target/`).
pub const IGNORE_DIRS: &[&str] = &[
    // VCS
    ".git",
    ".svn",
    ".hg",
    // Dependency trees
    "node_modules",
    "vendor",
    "Pods",
    // Build output
    "target",
    "build",
    "dist",
    ".next",
    ".nuxt",
    ".gradle",
    ".output",
    // Python
    "__pycache__",
    ".venv",
    "venv",
    ".mypy_cache",
    ".pytest_cache",
    // Caches / editor / OS
    ".cache",
    ".idea",
    ".DS_Store",
];

// ---------------------------------------------------------------------------
// Persistent application config (config.toml)
// ---------------------------------------------------------------------------

/// User-editable settings persisted in `~/Library/Application Support/oculus/config.toml`.
/// CLI flags always override these values.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Log-file size threshold in MB (default: 10).
    pub log_threshold_mb: u64,
    /// Streaming tail scan limit in MB (default: 20).
    pub stream_tail_mb: u64,
    /// What the user leaves out: patterns as in a `.gitignore`, or a regular
    /// expression after `re:` (see `exclude`).
    pub ignore_patterns: Vec<String>,
    /// File extensions (without leading dot, lowercase) eligible for indexing.
    pub allowed_extensions: Vec<String>,
    /// How far `allowed_extensions` has been given the defaults added since; 0 in a file from
    /// before this was kept (hence its own `default`, not `AppConfig`'s).
    #[serde(default)]
    pub extensions_revision: u32,
    /// When true, files with no extension (e.g. `Makefile`, `Dockerfile`) are indexed.
    pub index_extensionless: bool,
    /// When true, hidden files and folders (names starting with `.`) are
    /// indexed and shown, and `.env` files even where `.gitignore` lists them.
    pub show_hidden: bool,
    /// Files and folders outside the indexed folders that the GUI may open,
    /// because the user picked them in a dialog or dropped them on a window.
    /// Most recent last; capped by the GUI.
    pub granted_paths: Vec<String>,
    /// Files another app handed the GUI to view (Finder's Open With, Skein's
    /// Open Logs in Kairo): it may read them, never write them.
    pub read_granted_paths: Vec<String>,
    /// Set once the GUI has imported the paths of tabs restored from a version
    /// that predates `granted_paths`, so that import can only ever happen once.
    pub legacy_grants_imported: bool,
    /// The GUI's "Window background: Matte" setting, kept here (not only in the
    /// page's storage) so windows open with the right material from the start.
    pub matte_window: bool,
    /// Folders outside the indexed ones where Replace All may change files:
    /// each allowed once, in a native dialog.
    pub replace_folders: Vec<String>,
    /// The GUI looks for a new version when it starts and once a day (Settings
    /// › General › Updates). On unless the user turns it off, so a config.toml
    /// from before it was added checks too.
    pub check_updates: bool,
    /// The GUI's shortcuts the user changed (Settings › Shortcuts), by item of its list
    /// (ui/src/lib/shortcuts.json). Last: in the file they are tables.
    pub shortcuts: std::collections::BTreeMap<String, OwnKeys>,
}

/// An item's keys in place of its own; an empty list takes them away.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OwnKeys {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<String>>,
    /// In a terminal, on Linux.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<Vec<String>>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            log_threshold_mb: DEFAULT_LOG_THRESHOLD_BYTES / (1024 * 1024),
            stream_tail_mb: STREAM_TAIL_BYTES / (1024 * 1024),
            ignore_patterns: Vec::new(),
            allowed_extensions: default_extensions(),
            extensions_revision: EXTENSIONS_REVISION,
            index_extensionless: false,
            show_hidden: false,
            granted_paths: Vec::new(),
            read_granted_paths: Vec::new(),
            legacy_grants_imported: false,
            matte_window: false,
            replace_folders: Vec::new(),
            check_updates: true,
            shortcuts: Default::default(),
        }
    }
}

/// Bounds for the size settings. Values outside them are clamped on load, so a
/// hand-edited `config.toml` can't overflow the byte conversions below or make
/// every search read gigabytes of log tail.
pub const LOG_THRESHOLD_MB_RANGE: (u64, u64) = (1, 4096);
pub const STREAM_TAIL_MB_RANGE: (u64, u64) = (1, 1024);

impl AppConfig {
    /// Load from the config file, or return defaults if the file doesn't exist.
    pub fn load() -> Result<Self> {
        let path = config_path()?;
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path)?;
        let cfg: AppConfig = toml::from_str(&text)?;
        Ok(cfg.clamped().with_new_extensions())
    }

    /// Like `load`, but a file that can't be parsed doesn't stop the caller:
    /// it is moved aside to `config.toml.invalid` (so the next save can't
    /// overwrite whatever the user had in it) and the defaults are used.
    pub fn load_or_default() -> Self {
        match Self::load() {
            Ok(cfg) => cfg,
            Err(e) => {
                say_err!("config.toml could not be read, using defaults: {e}");
                if let Ok(path) = config_path() {
                    if path.exists() {
                        let _ = std::fs::rename(&path, path.with_extension("toml.invalid"));
                    }
                }
                Self::default()
            }
        }
    }

    /// Changes the settings in the file: read again first, so that what another program (the
    /// command line, while the app is open) wrote there stays. A file that can't be read is an
    /// error, and stays as it is. Returns the settings as they are now.
    pub fn change(f: impl FnOnce(&mut Self) -> Result<()>) -> Result<Self> {
        let path = config_path()?;
        // Held until the end: the app and the command line one after the other.
        let lock = std::fs::File::create(path.with_extension("toml.lock"))?;
        // A disk that knows no locks (some network homes) is written as before.
        let _ = lock.lock();
        let mut cfg = Self::load().map_err(|e| anyhow::anyhow!("config.toml could not be read: {e}"))?;
        f(&mut cfg)?;
        cfg.save()?;
        Ok(cfg)
    }

    /// Save the current config to disk, creating the file if needed.
    ///
    /// Written to a temporary file and renamed into place, so a crash mid-write
    /// leaves the previous config intact rather than a truncated one.
    pub fn save(&self) -> Result<()> {
        let path = config_path()?;
        let text = toml::to_string_pretty(self)?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Give a saved list the default types added since it was saved, once: one removed afterwards
    /// stays out. Each comes only with the type it goes with, so a list narrowed on purpose
    /// ("md" alone) is left as it is.
    fn with_new_extensions(mut self) -> Self {
        for &(revision, ext, with) in ADDED_EXTENSIONS {
            let has = |e: &str| self.allowed_extensions.iter().any(|x| x == e);
            if revision > self.extensions_revision && has(with) && !has(ext) {
                self.allowed_extensions.push(ext.to_string());
            }
        }
        self.extensions_revision = self.extensions_revision.max(EXTENSIONS_REVISION);
        self
    }

    /// Pull the size settings back into their supported ranges.
    pub fn clamped(mut self) -> Self {
        let clamp = |v: u64, (lo, hi): (u64, u64)| v.clamp(lo, hi);
        self.log_threshold_mb = clamp(self.log_threshold_mb, LOG_THRESHOLD_MB_RANGE);
        self.stream_tail_mb = clamp(self.stream_tail_mb, STREAM_TAIL_MB_RANGE);
        self
    }

    /// Convert to an `IndexConfig` usable by the indexer and search engines.
    pub fn to_index_config(&self) -> IndexConfig {
        const MB: u64 = 1024 * 1024;
        IndexConfig {
            log_threshold_bytes: self.log_threshold_mb.saturating_mul(MB),
            stream_tail_bytes: self.stream_tail_mb.saturating_mul(MB),
            ignore_patterns: self.ignore_patterns.clone(),
            allowed_extensions: self.allowed_extensions.clone(),
            index_extensionless: self.index_extensionless,
            show_hidden: self.show_hidden,
        }
    }
}

// ---------------------------------------------------------------------------
// Runtime indexing configuration
// ---------------------------------------------------------------------------

/// Runtime configuration passed through indexer and search calls.
/// Built from `AppConfig`, overridable per-command via CLI flags.
#[derive(Clone, Debug)]
pub struct IndexConfig {
    /// Files (logs) larger than this are stored as metadata only; searched by streaming.
    pub log_threshold_bytes: u64,
    /// Tail scan limit for streaming search of large log files.
    pub stream_tail_bytes: u64,
    /// Extra glob patterns to exclude during traversal (in addition to .gitignore rules).
    /// Patterns follow the same syntax as .gitignore. Example: `["*.bak", "tmp/**"]`.
    pub ignore_patterns: Vec<String>,
    /// File extensions (without leading dot, lowercase) eligible for indexing.
    pub allowed_extensions: Vec<String>,
    /// When true, files with no extension are indexed.
    pub index_extensionless: bool,
    /// When true, hidden files and folders are indexed (see `AppConfig::show_hidden`).
    pub show_hidden: bool,
}

impl Default for IndexConfig {
    fn default() -> Self {
        AppConfig::default().to_index_config()
    }
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// Returns the path to the SQLite database file.
/// Creates parent directories if they don't exist.
pub fn db_path() -> Result<PathBuf> {
    let dir = app_dir()?;
    Ok(dir.join("index.db"))
}

/// Returns the path to the user config file.
pub fn config_path() -> Result<PathBuf> {
    let dir = app_dir()?;
    Ok(dir.join("config.toml"))
}

/// The GUI's list of open windows, restored on the next launch.
pub fn session_path() -> Result<PathBuf> {
    Ok(app_dir()?.join("session.json"))
}

/// Where a save keeps a copy of the text it is writing until the write has
/// landed, so a crash mid-save can't lose the edit. See the GUI's save command.
pub fn recovery_dir() -> Result<PathBuf> {
    let dir = app_dir()?.join("recovery");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Where Replace All keeps the originals of the files it changes (see `journal`).
pub fn journal_dir() -> Result<PathBuf> {
    let dir = app_dir()?.join("replace-journal");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Where Find All writes its reports: outside every indexed folder, so a
/// report never turns up in the searches after it.
pub fn reports_dir() -> Result<PathBuf> {
    let dir = app_dir()?.join("reports");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The user's own colour schemes, one TOML file each (theme-kit DESIGN T4): imported ones and
/// the ones saved from Settings › Appearance.
pub fn schemes_dir() -> Result<PathBuf> {
    let dir = app_dir()?.join("schemes");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The user's themes (theme-kit TK12): one TOML file each, the whole look, as Skein's.
pub fn themes_dir() -> Result<PathBuf> {
    let dir = app_dir()?.join("themes");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The released app's identifier, as in `src-tauri/tauri.conf.json`.
pub const APP_ID: &str = "com.kairo.app";

/// The identifier of a copy: a build under another one.
static COPY_ID: OnceLock<String> = OnceLock::new();

/// Says which app this is, before anything reads the data folder. A build under another
/// identifier (a copy made to try something) gets a folder of its own; the command line
/// tool, which has none, says nothing and is the released app's.
pub fn identify(id: &str) {
    if id != APP_ID {
        let _ = COPY_ID.set(id.to_string());
    }
}

/// Whether this is the released app on its own data: no other identifier, no `OCULUS_DATA_DIR`.
pub fn is_the_real_one() -> bool {
    COPY_ID.get().is_none() && moved_dir().is_none()
}

/// Where this app keeps its own files, its databases among them.
pub fn data_dir() -> Result<PathBuf> {
    app_dir()
}

/// The folders where programs keep a person's settings and data (one and the same on macOS).
pub fn user_dirs() -> Option<(PathBuf, PathBuf)> {
    Some((dirs::config_dir()?, dirs::data_dir()?))
}

/// What the sessions half keeps (hosts, macros, logs, …). Not made here.
pub fn sessions_dir() -> Result<PathBuf> {
    Ok(app_dir()?.join("sessions"))
}

fn moved_dir() -> Option<PathBuf> {
    std::env::var_os("OCULUS_DATA_DIR").filter(|d| !d.is_empty()).map(PathBuf::from)
}

fn folder_in(base: &Path, copy: Option<&str>) -> PathBuf {
    match copy {
        Some(id) => base.join(id).join("oculus"),
        None => base.join("oculus"),
    }
}

/// `~/Library/Application Support/oculus`, or `$OCULUS_DATA_DIR` when set — so
/// benchmarks and experiments can run against a scratch index and config
/// without touching the real ones. A copy's is in a folder of its identifier.
fn app_dir() -> Result<PathBuf> {
    if let Some(dir) = moved_dir() {
        std::fs::create_dir_all(&dir)?;
        return Ok(dir);
    }
    let base = dirs::data_dir()
        .ok_or_else(|| anyhow::anyhow!("Could not determine platform data directory"))?;
    let dir = folder_in(&base, COPY_ID.get().map(String::as_str));
    std::fs::create_dir_all(&dir)?;
    // The index holds the notes' text: for the user only. On a Mac the folder above is so already.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        if std::fs::metadata(&dir).is_ok_and(|m| m.permissions().mode() & 0o077 != 0) {
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_never_gets_the_real_folder() {
        let base = Path::new("/data");
        assert_eq!(folder_in(base, None), Path::new("/data/oculus"));
        assert_eq!(folder_in(base, Some("com.kairo.next")), Path::new("/data/com.kairo.next/oculus"));
    }

    #[test]
    fn update_checks_are_on_when_config_toml_does_not_say() {
        // A config.toml written before the setting existed.
        let cfg: AppConfig = toml::from_str("show_hidden = true\nmatte_window = true\n").unwrap();
        assert!(cfg.check_updates);
        assert!(AppConfig::default().check_updates);
    }

    fn loaded(text: &str) -> AppConfig {
        toml::from_str::<AppConfig>(text).unwrap().with_new_extensions()
    }

    #[test]
    fn a_saved_list_gets_the_new_types_once() {
        let mut cfg = loaded("allowed_extensions = [\"md\", \"json\", \"csv\", \"p8\"]\n");
        assert_eq!(cfg.allowed_extensions, ["md", "json", "csv", "p8", "tsv", "jsonl", "ndjson", "xlsx", "xlsm", "db", "sqlite", "sqlite3", "db3"]);
        // Removed by the user, saved and read again: it stays out.
        cfg.allowed_extensions.retain(|e| e != "jsonl");
        let again = loaded(&toml::to_string_pretty(&cfg).unwrap());
        assert_eq!(again.allowed_extensions, ["md", "json", "csv", "p8", "tsv", "ndjson", "xlsx", "xlsm", "db", "sqlite", "sqlite3", "db3"]);
        // Saved by a version that knew the first revision: only what came since.
        assert_eq!(loaded("extensions_revision = 1\nallowed_extensions = [\"csv\"]\n").allowed_extensions, ["csv", "xlsx", "xlsm", "db", "sqlite", "sqlite3", "db3"]);
    }

    #[test]
    fn a_narrowed_list_and_the_defaults_get_nothing_more() {
        assert_eq!(loaded("allowed_extensions = [\"md\"]\n").allowed_extensions, ["md"]);
        assert_eq!(loaded("allowed_extensions = [\"json\", \"jsonl\"]\n").allowed_extensions, ["json", "jsonl", "ndjson"]);
        assert_eq!(loaded("show_hidden = true\n").allowed_extensions, default_extensions());
        assert_eq!(AppConfig::default().with_new_extensions().allowed_extensions, default_extensions());
    }

    #[test]
    fn update_checks_turned_off_stay_off() {
        let cfg: AppConfig = toml::from_str("check_updates = false\n").unwrap();
        assert!(!cfg.check_updates);
        let again: AppConfig = toml::from_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
        assert!(!again.check_updates);
    }

    #[test]
    fn changed_shortcuts_are_kept() {
        let mut cfg = AppConfig::default();
        cfg.shortcuts.insert("find".into(), OwnKeys { keys: Some(vec!["Ctrl+Shift+\\".into()]), terminal: None });
        cfg.shortcuts.insert("quit".into(), OwnKeys { keys: Some(vec![]), terminal: Some(vec!["Ctrl+Shift+Q".into()]) });
        assert_eq!(loaded(&toml::to_string_pretty(&cfg).unwrap()).shortcuts, cfg.shortcuts);
    }
}
