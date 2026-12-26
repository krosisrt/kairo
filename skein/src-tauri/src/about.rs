//! Settings › About: the version and where Skein keeps its files.

use crate::{hosts::Hosts, sessions::Sessions};

#[derive(serde::Serialize)]
pub struct AboutInfo {
    version: &'static str,
    /// The folder of hosts.toml, highlight.toml, macros/ and aliases.toml.
    config_dir: Option<String>,
    log_dir: Option<String>,
}

#[tauri::command]
pub fn about_info(hosts: tauri::State<'_, Hosts>, sessions: tauri::State<'_, Sessions>) -> AboutInfo {
    AboutInfo {
        version: skein::VERSION,
        config_dir: hosts.settings_path.as_ref().and_then(|p| p.parent()).map(|p| p.display().to_string()),
        log_dir: sessions.log_cfg.as_ref().map(|c| c.root.display().to_string()),
    }
}
