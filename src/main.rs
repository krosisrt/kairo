use std::path::PathBuf;
use std::time::Instant;

use anyhow::Result;
use clap::{Parser, Subcommand};
use oculus::{config, db, indexer, search, symbols, watcher, IndexConfig};

// ---------------------------------------------------------------------------
// CLI definition
// ---------------------------------------------------------------------------

#[derive(Parser)]
#[command(
    name = "oculus",
    version,
    about = "Fast local file search — hybrid FTS + streaming",
    long_about = None,
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Index a folder (incremental — only changed files are re-indexed).
    Index {
        /// Path to the folder to index.
        folder: PathBuf,
        /// Override the log-file size threshold (in MB).
        #[arg(long, value_name = "MB")]
        threshold: Option<u64>,
    },

    /// Search all indexed content.
    ///
    /// Supports multi-word queries and prefix matching.
    /// Large log files are searched via on-demand streaming.
    ///
    /// Examples:
    ///   oculus search "database timeout"
    ///   oculus search error auth
    Search {
        /// Search terms (space-separated words are AND-ed together).
        #[arg(required = true)]
        query: Vec<String>,
        /// Override the log-file size threshold (in MB) for streaming search.
        #[arg(long, value_name = "MB")]
        threshold: Option<u64>,
    },

    /// Re-scan all previously indexed folders (incremental).
    Reindex {
        /// Override the log-file size threshold (in MB).
        #[arg(long, value_name = "MB")]
        threshold: Option<u64>,
    },

    /// Watch all indexed folders for changes and re-index automatically.
    ///
    /// Runs until Ctrl+C. Uses FSEvents on macOS for low-latency notifications.
    Watch {
        /// Override the log-file size threshold (in MB).
        #[arg(long, value_name = "MB")]
        threshold: Option<u64>,
    },

    /// List the definitions in a code file (its outline).
    Symbols {
        /// The file to read.
        file: PathBuf,
    },

    /// Find where a name is defined, in indexed files of one language.
    ///
    /// Example: oculus defs parse_config --lang py
    Defs {
        name: String,
        /// The language, as a file extension (py, ts, rs, go, …).
        #[arg(long)]
        lang: String,
    },

    /// Find where a name is used, in indexed files of one language.
    ///
    /// Example: oculus refs parse_config --lang py
    Refs {
        name: String,
        /// The language, as a file extension (py, ts, rs, go, …).
        #[arg(long)]
        lang: String,
    },

    /// Manage tracked folders.
    #[command(subcommand)]
    Folders(FolderAction),

    /// Show database location and basic statistics.
    Info,

    /// View or modify the persistent configuration.
    #[command(subcommand)]
    Config(ConfigAction),
}

#[derive(Subcommand)]
enum FolderAction {
    /// List all tracked folders.
    List,
    /// Stop tracking a folder and purge its entries from the database.
    Remove {
        /// Path to the folder to remove.
        folder: PathBuf,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Print the current configuration (TOML format).
    Show {
        /// Print only the path to the config file.
        #[arg(long)]
        path: bool,
    },
    /// Reset the configuration file to factory defaults.
    Reset,
    /// Set a configuration value.
    ///
    /// Valid keys: log_threshold_mb, stream_tail_mb
    ///
    /// Examples:
    ///   oculus config set log_threshold_mb 20
    ///   oculus config set stream_tail_mb 50
    Set {
        /// Configuration key to change.
        key: String,
        /// New value.
        value: String,
    },
    /// Add a glob pattern to the ignore list.
    ///
    /// Uses .gitignore syntax. Examples: *.bak  tmp/**  *.swp
    IgnoreAdd {
        /// Glob pattern to ignore during indexing.
        pattern: String,
    },
    /// Remove a glob pattern from the ignore list.
    IgnoreRemove {
        /// Glob pattern to remove.
        pattern: String,
    },
    /// List all configured ignore patterns.
    IgnoreList,
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

fn main() -> Result<()> {
    let cli = Cli::parse();

    let app_cfg = config::AppConfig::load()?;
    let db_path = config::db_path()?;
    let mut conn = db::open(&db_path)?;
    // A database from before the substring index (schema v5): fill it once.
    if !db::substring_index_ready(&conn) {
        oculus::say_err!("Building the substring index (once, after an upgrade)…");
        indexer::build_substring_index(&mut conn, &mut |_, _| {})?;
    }
    // The word index's new form (schema v7).
    if !db::word_index_ready(&conn) {
        oculus::say_err!("Updating the word index (once, after an upgrade)…");
        indexer::rebuild_word_index(&mut conn, &mut |_, _| {})?;
        db::reclaim_free_space(&conn, 0)?;
    }
    // And from before the definitions index (schema v6).
    if !db::symbol_index_ready(&conn) {
        oculus::say_err!("Building the definitions index (once, after an upgrade)…");
        indexer::build_symbol_index(&mut conn, &mut |_, _| {})?;
    }

    match cli.command {
        Commands::Index { folder, threshold } => {
            let cfg = build_config(&app_cfg, threshold);
            let folder = folder.canonicalize().unwrap_or_else(|_| folder.clone());
            oculus::say!(
                "Indexing: {} (threshold: {} MB)",
                folder.display(),
                cfg.log_threshold_bytes / (1024 * 1024)
            );
            let start = Instant::now();
            indexer::index_folder(&mut conn, &folder, &cfg)?;
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            oculus::say!("Done in {:.2?}", start.elapsed());
        }

        Commands::Search { query, threshold } => {
            let cfg = build_config(&app_cfg, threshold);
            let query_str = query.join(" ");
            if query_str.trim().is_empty() {
                oculus::say_err!("Error: search query must not be empty.");
                std::process::exit(1);
            }

            let start = Instant::now();
            let results = search::search(&conn, &query_str, &cfg)?;
            let elapsed = start.elapsed();

            if results.is_empty() {
                oculus::say!("No results for: \"{}\"", query_str);
            } else {
                oculus::say!(
                    "{} result(s) for \"{}\" in {:.2?}\n",
                    results.len(),
                    query_str,
                    elapsed
                );
                for (i, r) in results.iter().enumerate() {
                    oculus::say!("[{}] {}  [{}]", i + 1, r.path, r.source);
                    oculus::say!("    {}\n", r.snippet);
                }
            }
        }

        Commands::Reindex { threshold } => {
            let cfg = build_config(&app_cfg, threshold);
            oculus::say!("Re-indexing all tracked folders…");
            let start = Instant::now();
            indexer::reindex(&mut conn, &cfg)?;
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            oculus::say!("Done in {:.2?}", start.elapsed());
        }

        Commands::Watch { threshold } => {
            let cfg = build_config(&app_cfg, threshold);
            watcher::watch(&cfg)?;
        }

        Commands::Symbols { file } => {
            let path = file.to_string_lossy();
            let text = std::fs::read_to_string(&file)?;
            let Some(lang) = symbols::Lang::detect(&path, &text) else {
                oculus::say_err!("Not a language with symbols: {}", file.display());
                std::process::exit(1);
            };
            for s in symbols::symbols(lang, &text) {
                let indent = "  ".repeat(s.depth as usize);
                oculus::say!("{:>5}  {indent}{} {}", s.line, s.kind.as_str(), s.name);
            }
        }

        Commands::Defs { name, lang } => {
            // The language's family is all `find_definitions` takes from the path.
            let from = format!("/.{lang}");
            for d in symbols::find_definitions(&conn, &name, &from, None)? {
                let owner = d.container.map(|c| format!(" in {c}")).unwrap_or_default();
                oculus::say!("{}:{}  {} {}{owner}", d.path, d.line, d.kind.as_str(), d.name);
            }
        }

        Commands::Refs { name, lang } => {
            let from = format!("/.{lang}");
            let start = Instant::now();
            let refs = symbols::find_references(&conn, &name, &from, None, &|| false)?;
            for file in &refs.files {
                oculus::say!("{}", file.path);
                for o in &file.occurrences {
                    let mark = if o.is_definition { "def" } else { "   " };
                    oculus::say!("{:>7} {mark}  {}", o.line, o.line_text.trim());
                }
            }
            let more = if refs.truncated { " (stopped there)" } else { "" };
            oculus::say!("\n{} in {} file(s), {:.2?}{more}", refs.total, refs.files.len(), start.elapsed());
        }

        Commands::Folders(action) => match action {
            FolderAction::List => {
                let folders = list_folders(&conn)?;
                if folders.is_empty() {
                    oculus::say!("No tracked folders. Use `oculus index <folder>` to add one.");
                } else {
                    oculus::say!("{} tracked folder(s):", folders.len());
                    for f in &folders {
                        oculus::say!("  {}", f);
                    }
                }
            }
            FolderAction::Remove { folder } => {
                let folder = folder.canonicalize().unwrap_or_else(|_| folder.clone());
                let path_str = folder.to_string_lossy();
                // Purge every file under this folder (and nothing beside it).
                let deleted_files = indexer::remove_under(&mut conn, &path_str)?.len();
                conn.execute("DELETE FROM indexed_folders WHERE path = ?1", [path_str.as_ref()])?;
                oculus::say!(
                    "Removed {} and purged {} file entries.",
                    folder.display(),
                    deleted_files
                );
            }
        },

        Commands::Info => {
            print_info(&conn, &db_path, &app_cfg)?;
        }

        Commands::Config(action) => {
            handle_config(action, &app_cfg)?;
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Build an `IndexConfig` from the persisted app config, with optional CLI override.
fn build_config(app_cfg: &config::AppConfig, threshold_mb: Option<u64>) -> IndexConfig {
    let mut cfg = app_cfg.to_index_config();
    if let Some(mb) = threshold_mb {
        cfg.log_threshold_bytes = mb * 1024 * 1024;
    }
    cfg
}

fn list_folders(conn: &rusqlite::Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT path FROM indexed_folders ORDER BY path")?;
    let result: Vec<String> = stmt
        .query_map([], |row| row.get(0))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

fn print_info(
    conn: &rusqlite::Connection,
    db_path: &std::path::Path,
    app_cfg: &config::AppConfig,
) -> Result<()> {
    let file_count: u64 = conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))?;
    let fts_count: u64 = conn.query_row("SELECT COUNT(*) FROM file_index", [], |r| r.get(0))?;
    let folder_count: u64 =
        conn.query_row("SELECT COUNT(*) FROM indexed_folders", [], |r| r.get(0))?;

    oculus::say!("Database:          {}", db_path.display());
    oculus::say!("Config:            {}", config::config_path()?.display());
    oculus::say!("Indexed files:     {}", file_count);
    oculus::say!("FTS entries:       {}", fts_count);
    oculus::say!("Tracked folders:   {}", folder_count);
    oculus::say!(
        "Log threshold:     {} MB",
        app_cfg.log_threshold_mb
    );
    Ok(())
}

fn handle_config(action: ConfigAction, current: &config::AppConfig) -> Result<()> {
    let cfg_path = config::config_path()?;

    match action {
        ConfigAction::Show { path } => {
            if path {
                oculus::say!("{}", cfg_path.display());
            } else {
                let text = toml::to_string_pretty(current)?;
                oculus::say!("# {}\n{}", cfg_path.display(), text);
            }
        }

        ConfigAction::Reset => {
            config::AppConfig::default().save()?;
            oculus::say!("Config reset to defaults: {}", cfg_path.display());
        }

        ConfigAction::Set { key, value } => {
            let mut cfg = config::AppConfig::load()?;
            match key.as_str() {
                "log_threshold_mb" => {
                    let v: u64 = value.parse().map_err(|_| anyhow::anyhow!("Value must be an integer (MB)"))?;
                    cfg.log_threshold_mb = v;
                    oculus::say!("log_threshold_mb = {}", v);
                }
                "stream_tail_mb" => {
                    let v: u64 = value.parse().map_err(|_| anyhow::anyhow!("Value must be an integer (MB)"))?;
                    cfg.stream_tail_mb = v;
                    oculus::say!("stream_tail_mb = {}", v);
                }
                _ => {
                    anyhow::bail!(
                        "Unknown key {:?}. Valid keys: log_threshold_mb, stream_tail_mb",
                        key
                    );
                }
            }
            cfg.save()?;
            oculus::say!("Saved to {}", cfg_path.display());
        }

        ConfigAction::IgnoreAdd { pattern } => {
            oculus::exclude::check(&pattern).map_err(|e| anyhow::anyhow!("{pattern:?}: {e}"))?;
            let mut cfg = config::AppConfig::load()?;
            if cfg.ignore_patterns.contains(&pattern) {
                oculus::say!("Pattern {:?} is already in the ignore list.", pattern);
            } else {
                cfg.ignore_patterns.push(pattern.clone());
                cfg.save()?;
                oculus::say!("Added {:?} to ignore patterns.", pattern);
            }
        }

        ConfigAction::IgnoreRemove { pattern } => {
            let mut cfg = config::AppConfig::load()?;
            let before = cfg.ignore_patterns.len();
            cfg.ignore_patterns.retain(|p| p != &pattern);
            if cfg.ignore_patterns.len() == before {
                oculus::say!("Pattern {:?} was not in the ignore list.", pattern);
            } else {
                cfg.save()?;
                oculus::say!("Removed {:?} from ignore patterns.", pattern);
            }
        }

        ConfigAction::IgnoreList => {
            let cfg = config::AppConfig::load()?;
            if cfg.ignore_patterns.is_empty() {
                oculus::say!("No custom ignore patterns configured.");
            } else {
                oculus::say!("{} ignore pattern(s):", cfg.ignore_patterns.len());
                for p in &cfg.ignore_patterns {
                    oculus::say!("  {}", p);
                }
            }
        }
    }

    Ok(())
}
