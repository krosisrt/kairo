//! Settings › Appearance (theme-kit TK3, DESIGN §6): the interface and accent (`[app]`), the
//! terminal colours, font and size in `[defaults]` of `hosts.toml`. The installed fonts, the
//! schemes, the themes and the window's material are Kairo's (`src-tauri/src/`).
//! Every write emits `hosts-changed`, so the main window redraws at once (it is the preview).

use crate::hosts::Hosts;
use serde::Serialize;
use skein::settings::{self, App, Resolved};
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize)]
pub struct AppearanceView {
    app: App,
    /// skein's values and `[defaults]`: `terminal`, `font`, `font_size` …
    defaults: Vec<Resolved>,
    /// `[defaults]` still has M2's `theme` (read into `terminal`): the first write of the
    /// colours removes it.
    legacy_theme: bool,
}

#[tauri::command]
pub fn appearance_settings(hosts: State<'_, Hosts>) -> Result<AppearanceView, String> {
    let s = hosts.settings()?;
    Ok(AppearanceView { defaults: s.resolve_defaults(), legacy_theme: s.defaults.theme.is_some(), app: s.app })
}

/// One `[defaults]` setting (`value: null` removes it).
#[tauri::command]
pub fn defaults_setting_set(
    hosts: State<'_, Hosts>,
    app: AppHandle,
    key: String,
    value: Option<serde_json::Value>,
) -> Result<(), String> {
    let path = hosts.settings_path.as_ref().ok_or("no config folder")?;
    settings::set_defaults_value(path, &key, value.as_ref())?;
    let _ = app.emit("hosts-changed", ());
    Ok(())
}

/// `appearance`, `accent`, `window_opacity` or `text_strength` in `[app]` (`value: null` goes
/// back to skein's own).
#[tauri::command]
pub fn app_setting_set(hosts: State<'_, Hosts>, app: AppHandle, key: String, value: Option<String>) -> Result<(), String> {
    let path = hosts.settings_path.as_ref().ok_or("no config folder")?;
    settings::set_app_value(path, &key, value.as_deref())?;
    let _ = app.emit("hosts-changed", ());
    Ok(())
}
