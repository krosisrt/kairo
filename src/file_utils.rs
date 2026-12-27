use std::io::Read;
use std::path::Path;

use crate::config::IGNORE_DIRS;

/// Logical classification of a file, used to select the indexing strategy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKind {
    /// Markdown notes, plain text, CSV — stable, fully indexed into FTS5.
    Note,
    /// Config files (JSON, YAML, INI, CONF) — fully indexed.
    Config,
    /// Log files — large ones use streaming search instead of full FTS indexing.
    Log,
    /// Files that typically hold credentials (`.env`, private keys): listed by
    /// name only. Their text is never stored in the index, so it can't turn up
    /// in a search.
    Secret,
    /// SQLite files: listed by name only, opened in a database tab (see `database_file`).
    Database,
}

impl FileKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            FileKind::Note => "note",
            FileKind::Config => "config",
            FileKind::Log => "log",
            FileKind::Secret => "secret",
            FileKind::Database => "database",
        }
    }
}

impl std::fmt::Display for FileKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Returns true if the file is eligible for indexing based on its extension.
///
/// `allowed` is the user-configured list of extensions (without leading dot,
/// compared case-insensitively). Files with no extension are indexed only when
/// `index_extensionless` is true.
pub fn is_allowed_extension(path: &Path, allowed: &[String], index_extensionless: bool) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => {
            let ext = ext.to_lowercase();
            allowed.iter().any(|a| a.eq_ignore_ascii_case(&ext))
        }
        None => index_extensionless,
    }
}

/// A hidden name: one starting with a dot (`.env`, `.github`).
pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.')
}

/// `.env` and its variants (`.env.local`, `.env.production`), the files that
/// "Show hidden files" brings in even where `.gitignore` lists them.
pub fn is_env_name(name: &str) -> bool {
    name == ".env" || name.starts_with(".env.")
}

/// Templates of `.env` that hold no real values, so are indexed like any file.
const ENV_TEMPLATES: &[&str] = &[".env.example", ".env.sample", ".env.template", ".env.dist"];

/// The same with a name before it (`example.env`).
const ENV_TEMPLATE_STEMS: &[&str] = &["example", "sample", "template", "dist"];

/// Files that typically hold credentials: indexed by name only.
pub fn is_secret_name(name: &str) -> bool {
    const NAMES: &[&str] = &[
        ".netrc", ".pgpass", ".git-credentials", ".npmrc", ".pypirc",
        "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519",
    ];
    const EXTENSIONS: &[&str] = &["pem", "key", "p12", "pfx", "jks", "keystore"];
    if is_env_name(name) {
        return !ENV_TEMPLATES.contains(&name);
    }
    if NAMES.contains(&name) {
        return true;
    }
    // `prod.env` is an env file as `.env.prod` is.
    if let Some((stem, "env")) = name.to_ascii_lowercase().rsplit_once('.') {
        return !ENV_TEMPLATE_STEMS.contains(&stem);
    }
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Whether a file is indexed (and shown) under `cfg`: by its extension, and,
/// for a hidden file, only when hidden files are shown. A hidden file is also
/// taken by its whole name: `.env.local` or `.gitignore` have no extension
/// worth judging (Rust reads `.gitignore` as having none, `.env.local` as
/// "local").
pub fn is_eligible(path: &Path, cfg: &crate::config::IndexConfig) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    if crate::workbook::is_lock_file(&name) {
        return false;
    }
    if is_hidden_name(&name) {
        if !cfg.show_hidden {
            return false;
        }
        if is_env_name(&name) || path.extension().is_none() {
            return true;
        }
    }
    is_allowed_extension(path, &cfg.allowed_extensions, cfg.index_extensionless)
}

/// Returns true if this directory name should be skipped during traversal.
pub fn is_ignored_dir(name: &str) -> bool {
    IGNORE_DIRS.contains(&name)
}

/// Heuristically detects binary files by scanning the first 512 bytes for null bytes.
/// Returns true (treat as binary / skip) if the file cannot be opened or contains nulls.
pub fn is_binary(path: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else {
        return true;
    };
    let mut buf = [0u8; 512];
    let n = f.read(&mut buf).unwrap_or(0);
    buf[..n].contains(&0)
}

/// Classify a file as Secret (by name), or Note, Config or Log by its
/// extension; a hidden file with no extension (`.gitignore`) or a `.env`
/// template is Config. A SQLite file goes by its name here; the indexer looks
/// at its first bytes before it lists one.
pub fn classify(path: &Path) -> FileKind {
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    if is_secret_name(&name) {
        return FileKind::Secret;
    }
    if is_hidden_name(&name) && (path.extension().is_none() || is_env_name(&name)) {
        return FileKind::Config;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    if crate::database_file::has_name(path) {
        return FileKind::Database;
    }
    if crate::log_filter::is_log(&name) {
        return FileKind::Log;
    }
    match ext.as_str() {
        "conf" | "ini" | "json" | "yaml" | "yml" => FileKind::Config,
        _ => FileKind::Note,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    // -- extension filter --

    fn default_allowed() -> Vec<String> {
        crate::config::ALLOWED_EXTENSIONS
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    #[test]
    fn allowed_extensions_accepted() {
        let allowed = default_allowed();
        for ext in ["txt", "log", "md", "json", "yaml", "yml", "csv", "tsv", "conf", "ini"] {
            let path = std::path::PathBuf::from(format!("file.{}", ext));
            assert!(is_allowed_extension(&path, &allowed, false), "{} should be allowed", ext);
        }
    }

    #[test]
    fn allowed_extension_matching_is_case_insensitive() {
        let allowed = default_allowed();
        assert!(is_allowed_extension(std::path::Path::new("NOTES.MD"), &allowed, false));
        assert!(is_allowed_extension(std::path::Path::new("app.LOG"), &allowed, false));
    }

    #[test]
    fn disallowed_extensions_rejected() {
        let allowed = default_allowed();
        for ext in ["rs", "exe", "png", "pdf", "zip", "mp4"] {
            let path = std::path::PathBuf::from(format!("file.{}", ext));
            assert!(!is_allowed_extension(&path, &allowed, false), "{} should be rejected", ext);
        }
    }

    #[test]
    fn custom_extension_list_respected() {
        let allowed = vec!["rs".to_string(), "toml".to_string()];
        assert!(is_allowed_extension(std::path::Path::new("main.rs"), &allowed, false));
        assert!(is_allowed_extension(std::path::Path::new("Cargo.toml"), &allowed, false));
        assert!(!is_allowed_extension(std::path::Path::new("notes.md"), &allowed, false));
    }

    #[test]
    fn no_extension_gated_by_flag() {
        let allowed = default_allowed();
        // Off by default → extensionless files rejected.
        assert!(!is_allowed_extension(std::path::Path::new("Makefile"), &allowed, false));
        // Opt-in → extensionless files accepted.
        assert!(is_allowed_extension(std::path::Path::new("Makefile"), &allowed, true));
        assert!(is_allowed_extension(std::path::Path::new("Dockerfile"), &allowed, true));
    }

    // -- ignored dirs --

    #[test]
    fn ignored_dirs_matched() {
        for dir in [".git", "node_modules", "target", "build"] {
            assert!(is_ignored_dir(dir), "{} should be ignored", dir);
        }
    }

    #[test]
    fn normal_dirs_not_ignored() {
        for dir in ["src", "docs", "notes", "logs"] {
            assert!(!is_ignored_dir(dir), "{} should not be ignored", dir);
        }
    }

    // -- binary detection --

    #[test]
    fn text_file_not_binary() {
        let mut f = NamedTempFile::new().unwrap();
        f.write_all(b"Hello, world!\nThis is a text file.\n").unwrap();
        assert!(!is_binary(f.path()));
    }

    #[test]
    fn binary_file_detected() {
        let mut f = NamedTempFile::new().unwrap();
        f.write_all(b"\x00\x01\x02\x03binary content here").unwrap();
        assert!(is_binary(f.path()));
    }

    // -- classification --

    #[test]
    fn classify_log_files() {
        assert_eq!(classify(std::path::Path::new("app.log")), FileKind::Log);
    }

    #[test]
    fn classify_config_files() {
        for ext in ["json", "yaml", "yml", "conf", "ini"] {
            assert_eq!(
                classify(&std::path::PathBuf::from(format!("file.{}", ext))),
                FileKind::Config,
                "{} should be Config",
                ext
            );
        }
    }

    #[test]
    fn classify_note_files() {
        for ext in ["md", "txt", "csv"] {
            assert_eq!(
                classify(&std::path::PathBuf::from(format!("file.{}", ext))),
                FileKind::Note,
                "{} should be Note",
                ext
            );
        }
    }

    // -- hidden files --

    fn cfg(show_hidden: bool) -> crate::config::IndexConfig {
        crate::config::IndexConfig { show_hidden, ..Default::default() }
    }

    #[test]
    fn hidden_files_only_when_shown() {
        let p = std::path::Path::new;
        for name in [".env", ".env.local", ".gitignore", ".editorconfig", ".eslintrc.json"] {
            assert!(!is_eligible(&p("/r").join(name), &cfg(false)), "{name} hidden by default");
            assert!(is_eligible(&p("/r").join(name), &cfg(true)), "{name} shown when asked");
        }
        // Still judged by extension when it has a real one.
        assert!(!is_eligible(p("/r/.cache.bin"), &cfg(true)));
        // Ordinary files are unaffected either way.
        assert!(is_eligible(p("/r/notes.md"), &cfg(false)));
        assert!(!is_eligible(p("/r/Makefile"), &cfg(true)));
    }

    #[test]
    fn secrets_are_classified_by_name() {
        let p = std::path::Path::new;
        for name in [".env", ".env.local", ".env.production", "server.pem", "tls.KEY", "id_ed25519", ".netrc", "prod.env", "secrets.ENV"] {
            assert_eq!(classify(p(name)), FileKind::Secret, "{name}");
        }
        for name in [".env.example", ".env.sample", "id_ed25519.pub", "keys.md", ".envrc", "example.env", "sample.env", "env.md"] {
            assert_ne!(classify(p(name)), FileKind::Secret, "{name}");
        }
        assert_eq!(classify(p("notes.db")), FileKind::Database);
        for name in ["app.log", "app.log.1", "APP.LOG.12", "nohup.out"] {
            assert_eq!(classify(p(name)), FileKind::Log, "{name}");
        }
        for name in ["catalog.1", "out", "logs.md"] {
            assert_ne!(classify(p(name)), FileKind::Log, "{name}");
        }
        assert_eq!(classify(p(".gitignore")), FileKind::Config);
        assert_eq!(classify(p(".env.example")), FileKind::Config);
    }
}
