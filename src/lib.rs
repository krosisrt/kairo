//! # oculus
//!
//! Fast local file search with a hybrid FTS + streaming architecture.
//!
//! ## Architecture
//!
//! - **Small/stable files** (notes, configs, markdown, small logs) are fully
//!   indexed into SQLite FTS5, enabling sub-millisecond repeated searches.
//! - **Large log files** (above the configurable threshold, default 10 MB) are
//!   stored in the `files` metadata table only. At query time they are scanned
//!   in parallel from their tail using a streaming engine — keeping the DB lean
//!   and search results fresh even for rapidly rotating logs.
//!
//! ## Using as a library (e.g. from a Tauri UI)
//!
//! ```rust,no_run
//! use oculus::{config::IndexConfig, db, indexer, search};
//! use std::path::Path;
//!
//! let db_path = oculus::config::db_path().unwrap();
//! let mut conn = db::open(&db_path).unwrap();
//! let cfg = IndexConfig::default();
//!
//! indexer::index_folder(&mut conn, Path::new("/Users/me/notes"), &cfg).unwrap();
//!
//! let results = search::search(&conn, "database timeout", &cfg).unwrap();
//! for r in &results {
//!     println!("{}: {}", r.path, r.snippet);
//! }
//! ```

/// `println!` that never panics. The standard one does when stdout is gone (a
/// closed terminal or pipe the app was started from), and in the GUI that ended
/// the indexing thread: nothing new was indexed until the next launch.
#[macro_export]
macro_rules! say {
    ($($arg:tt)*) => {{
        let _ = ::std::io::Write::write_fmt(&mut ::std::io::stdout(), format_args!("{}\n", format_args!($($arg)*)));
    }};
}

/// `eprintln!` that never panics (see `say!`).
#[macro_export]
macro_rules! say_err {
    ($($arg:tt)*) => {{
        let _ = ::std::io::Write::write_fmt(&mut ::std::io::stderr(), format_args!("{}\n", format_args!($($arg)*)));
    }};
}

pub mod config;
pub mod database_file;
pub mod db;
pub mod exclude;
pub mod file_utils;
pub mod find;
pub mod indexer;
pub mod journal;
pub mod labels;
pub mod locate;
pub mod recent;
pub mod recipe;
pub mod regex_check;
pub mod log_filter;
pub mod replace;
pub mod search;
pub mod symbols;
pub mod syntax_scope;
pub mod text;
pub mod usage;
pub mod watcher;
pub mod workbook;

// Convenience re-exports — the types most callers will need.
pub use config::{AppConfig, IndexConfig};
pub use search::SearchResult;
