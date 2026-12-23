//! The menu bar (macOS). On Linux the page has it behind a button: ui/src/lib/appMenu.ts holds the
//! same items; keep the two in step.
//!
//! Tauri's default macOS menu, plus Settings, Check for Updates (macOS), a File menu for windows and
//! documents, a Go menu for moving around code, and with Quit as our own item: the predefined Quit calls
//! `terminate:` directly, which skips the unsaved-changes check, while ours asks
//! each window first (see `windows::request_quit`).

use tauri::menu::{AboutMetadata, CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager};

use crate::windows;

const QUIT_ID: &str = "app-quit";
const SETTINGS_ID: &str = "app-settings";
const NEW_WINDOW_ID: &str = "file-new-window";
const NEW_DOCUMENT_ID: &str = "file-new-document";
const SHOW_HIDDEN_ID: &str = "view-show-hidden";
const CHECK_UPDATES_ID: &str = "app-check-updates";

/// View › Show Hidden Files, kept so a change made in Settings ticks it too.
struct ShowHiddenItem(CheckMenuItem<tauri::Wry>);
/// Go menu items: `go-<action>`, sent to the window in use as `menu-go`.
const GO_PREFIX: &str = "go-";
const GO_ITEMS: &[(&str, &str, &str)] = &[
    ("back", "Back", "Ctrl+Minus"),
    ("forward", "Forward", "Ctrl+Shift+Minus"),
    ("", "", ""),
    ("definition", "Go to Definition", "F12"),
    ("references", "Find All References", "Shift+F12"),
    ("rename", "Rename Symbol…", "F2"),
    ("", "", ""),
    ("symbolsInFile", "Go to Symbol in File…", "CmdOrCtrl+Shift+O"),
    ("symbolsInWorkspace", "Go to Symbol in Workspace…", "CmdOrCtrl+T"),
    ("", "", ""),
    ("goToLine", "Go to Line…", "Ctrl+G"),
    ("bracket", "Go to Bracket", "CmdOrCtrl+Shift+Backslash"),
];

/// Edit menu find items, sent like the Go menu's.
const FIND_ITEMS: &[(&str, &str, &str)] = &[
    ("find", "Find…", "CmdOrCtrl+F"),
    ("findReplace", "Find and Replace…", "CmdOrCtrl+Alt+F"),
    ("findInFiles", "Find in Files…", "CmdOrCtrl+Shift+F"),
    ("replaceHistory", "Replace History…", ""),
];

/// Tools menu items (the toolbox), sent like the Go menu's. Inspect and Tools…
/// are also keys the page handles; the rest act once, so they carry no key,
/// except Run Selection in Terminal, whose ⌃⌘↩ only the menu handles.
const TOOLS_ITEMS: &[(&str, &str, &str)] = &[
    ("inspect", "Inspect Value", "CmdOrCtrl+I"),
    ("tools", "Tools…", "CmdOrCtrl+Shift+P"),
    ("", "", ""),
    ("generate", "Generate…", ""),
    ("insertUuid", "Insert UUID", ""),
    ("insertNow", "Insert Current Time", ""),
    ("", "", ""),
    ("toggleInvisibles", "Show Invisible Characters", ""),
    ("regexChecker", "Regex Checker…", ""),
    ("", "", ""),
    ("runInTerminal", "Run Selection in Terminal", "Ctrl+CmdOrCtrl+Enter"),
    ("runInSkein", "Run in Skein…", ""),
];

/// Linux's About dialog (owner, 2026-12-18: what Settings › About has, no copyright). macOS's panel
/// takes its text from the bundle's Credits.rtf (src-tauri/macos/Credits.rtf): centred, small, with a
/// link, and readable in dark mode, which plain-text credits are not.
const ABOUT_DESCRIPTION: &str = "Notes and logs, indexed and searched as you type.";
const ABOUT_WEBSITE: &str = "https://github.com/krosisrt/kairo";

pub fn build(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let pkg = app.package_info();
    // macOS shows "Version <version> (<short_version>)": the build number in the parentheses,
    // as Settings › About has it, not the version a second time. No credits here: the panel then
    // reads Credits.rtf from the bundle. Comments and website are what Linux's dialog shows.
    let about = AboutMetadata {
        name: Some(pkg.name.clone()),
        version: Some(pkg.version.to_string()),
        short_version: Some(env!("BUILD_NUMBER").to_string()),
        comments: Some(ABOUT_DESCRIPTION.to_string()),
        website: Some(ABOUT_WEBSITE.to_string()),
        website_label: Some("github.com/krosisrt/kairo".to_string()),
        ..Default::default()
    };
    let quit = MenuItem::with_id(app, QUIT_ID, format!("Quit {}", pkg.name), true, Some("CmdOrCtrl+Q"))?;
    let settings = MenuItem::with_id(app, SETTINGS_ID, "Settings…", true, Some("CmdOrCtrl+,"))?;
    let new_window = MenuItem::with_id(app, NEW_WINDOW_ID, "New Window", true, Some("CmdOrCtrl+Shift+N"))?;
    let new_document = MenuItem::with_id(app, NEW_DOCUMENT_ID, "New Document", true, Some("CmdOrCtrl+N"))?;

    let app_menu = Submenu::with_items(
        app,
        pkg.name.clone(),
        true,
        &[
            &PredefinedMenuItem::about(app, None, Some(about))?,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    // Releases are built for Apple silicon Macs only, so only there does Kairo look for them.
    #[cfg(target_os = "macos")]
    app_menu.insert(&MenuItem::with_id(app, CHECK_UPDATES_ID, "Check for Updates…", true, None::<&str>)?, 1)?;
    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &new_window,
            &new_document,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    // Find items go to the window like the Go menu's (`menu-go`). The page
    // handles the same keys itself first; these make them findable.
    edit_menu.append(&PredefinedMenuItem::separator(app)?)?;
    for (action, label, keys) in FIND_ITEMS {
        let keys = (!keys.is_empty()).then_some(*keys);
        edit_menu.append(&MenuItem::with_id(app, format!("{GO_PREFIX}{action}"), *label, true, keys)?)?;
    }
    // Close Pane: the focused pane, when another is open (its documents first).
    let close_column = MenuItem::with_id(app, format!("{GO_PREFIX}closeColumn"), "Close Pane", true, None::<&str>)?;
    let shown = app.try_state::<crate::commands::AppState>().is_some_and(|s| s.app_cfg.lock().unwrap().show_hidden);
    let show_hidden = CheckMenuItem::with_id(app, SHOW_HIDDEN_ID, "Show Hidden Files", true, shown, Some("CmdOrCtrl+Shift+Period"))?;
    app.manage(ShowHiddenItem(show_hidden.clone()));
    let refresh = MenuItem::with_id(app, format!("{GO_PREFIX}refresh"), "Refresh Index", true, Some("CmdOrCtrl+R"))?;
    let view_menu = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &show_hidden,
            &refresh,
            &PredefinedMenuItem::separator(app)?,
            &close_column,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;
    let go_menu = Submenu::new(app, "Go", true)?;
    for (action, label, keys) in GO_ITEMS {
        if action.is_empty() {
            go_menu.append(&PredefinedMenuItem::separator(app)?)?;
        } else {
            go_menu.append(&MenuItem::with_id(app, format!("{GO_PREFIX}{action}"), *label, true, Some(*keys))?)?;
        }
    }
    let tools_menu = Submenu::new(app, "Tools", true)?;
    for (action, label, keys) in TOOLS_ITEMS {
        if action.is_empty() {
            tools_menu.append(&PredefinedMenuItem::separator(app)?)?;
        } else {
            let keys = (!keys.is_empty()).then_some(*keys);
            tools_menu.append(&MenuItem::with_id(app, format!("{GO_PREFIX}{action}"), *label, true, keys)?)?;
        }
    }
    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    // macOS lists the open windows here (and handles ⌘` between them).
    #[cfg(target_os = "macos")]
    window_menu.set_as_windows_menu_for_nsapp()?;
    let help_menu = Submenu::with_items(app, "Help", true, &[])?;

    Menu::with_items(
        app,
        &[&app_menu, &file_menu, &edit_menu, &view_menu, &go_menu, &tools_menu, &window_menu, &help_menu],
    )
}

/// Tick (or untick) View › Show Hidden Files.
pub fn set_show_hidden_checked(app: &AppHandle, value: bool) {
    if let Some(item) = app.try_state::<ShowHiddenItem>() {
        let _ = item.0.set_checked(value);
    }
}

pub fn handle_event(app: &AppHandle, id: &str) {
    match id {
        SHOW_HIDDEN_ID => {
            let shown = app.state::<crate::commands::AppState>().app_cfg.lock().unwrap().show_hidden;
            if let Err(e) = crate::commands::apply_show_hidden(app, !shown) {
                oculus::say_err!("could not change Show Hidden Files: {e}");
                // The click ticked it already: put it back.
                set_show_hidden_checked(app, shown);
            }
        }
        QUIT_ID => windows::request_quit(app),
        SETTINGS_ID => {
            tauri::async_runtime::spawn(crate::commands::open_settings_window(None, app.clone()));
        }
        NEW_WINDOW_ID => {
            if let Err(e) = windows::open_new(app, None) {
                oculus::say_err!("could not open a window: {e}");
            }
        }
        // The window in use shows the check and its answer; with none open
        // (only Settings, say), the last one comes back and checks once loaded.
        CHECK_UPDATES_ID => match windows::current(app) {
            Some(w) => {
                let _ = w.set_focus();
                let _ = app.emit_to(w.label(), "menu-check-updates", ());
            }
            None => {
                let init = windows::WindowInit { check_updates: true, ..Default::default() };
                if let Err(e) = windows::reopen(app, init) {
                    oculus::say_err!("could not open a window: {e}");
                }
            }
        },
        // The window in use creates it, in its own default folder logic.
        NEW_DOCUMENT_ID => match windows::current(app) {
            Some(w) => {
                let _ = app.emit_to(w.label(), "menu-new-document", ());
            }
            None => {
                let _ = windows::open_new(app, None);
            }
        },
        _ => {
            if let (Some(action), Some(w)) = (id.strip_prefix(GO_PREFIX), windows::current(app)) {
                let _ = app.emit_to(w.label(), "menu-go", action);
            }
        }
    }
}
