//! The menu bar (macOS). On Linux the page has it behind a button: ui/src/lib/appMenu.ts holds the
//! same items; keep the two in step.
//!
//! Tauri's default macOS menu, plus Settings, Check for Updates (macOS), a File menu for windows and
//! documents, a Go menu for moving around code, a Session menu for terminals and hosts, and with Quit as our own item: the predefined Quit calls
//! `terminate:` directly, which skips the unsaved-changes check, while ours asks
//! each window first (see `windows::request_quit`).

use std::collections::BTreeMap;
use std::sync::Mutex;

use oculus::config::OwnKeys;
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
/// The menu is built again when a shortcut changes, so the item is replaced.
struct ShowHiddenItem(Mutex<CheckMenuItem<tauri::Wry>>);
/// The app's keys, the page's own list (ui/src/lib/shortcuts.ts): an item's first key on this system.
/// Only macOS has a menu bar.
const SHORTCUTS: &str = include_str!("../../ui/src/lib/shortcuts.json");

#[derive(serde::Deserialize)]
struct Shortcut {
    id: String,
    mac: Vec<String>,
    linux: Vec<String>,
}

struct Keys {
    list: Vec<Shortcut>,
    /// The user's (Settings › Shortcuts).
    own: BTreeMap<String, OwnKeys>,
}

impl Keys {
    fn read(own: BTreeMap<String, OwnKeys>) -> Self {
        Self { list: serde_json::from_str(SHORTCUTS).expect("shortcuts.json is part of the app"), own }
    }

    fn of(&self, id: &str) -> Option<&str> {
        let listed = self.list.iter().find(|s| s.id == id)?;
        let keys = self.own.get(id).and_then(|o| o.keys.as_ref()).unwrap_or(&listed.mac);
        // One written by hand that a menu cannot have must not keep the app from starting.
        keys.first().map(String::as_str).filter(|k| is_key(k))
    }
}

/// A key as Settings › Shortcuts writes them: `Ctrl+Shift+F`, `F12`, `Alt+Cmd+ArrowLeft`.
fn is_key(keys: &str) -> bool {
    let (mods, key) = keys.rsplit_once('+').map_or((None, keys), |(m, k)| (Some(m), k));
    let one = matches!(key.as_bytes(), [b'A'..=b'Z' | b'0'..=b'9' | b',' | b'.' | b'/' | b'\\' | b'[' | b']' | b'=' | b'-']);
    let named = matches!(key, "Enter" | "Space" | "Tab" | "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown")
        || key.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n));
    (one || named) && mods.is_none_or(|m| m.split('+').all(|m| matches!(m, "Ctrl" | "Shift" | "Alt" | "Cmd")))
}

/// The keys the page wants kept are the list's items, with keys a menu can have or the list's own.
pub fn check_keys(own: &BTreeMap<String, OwnKeys>) -> Result<(), String> {
    let list = Keys::read(BTreeMap::new()).list;
    for (id, o) in own {
        let item = list.iter().find(|s| s.id == *id).ok_or_else(|| format!("{id} is not a shortcut of Kairo"))?;
        for k in o.keys.iter().chain(&o.terminal).flatten() {
            if !is_key(k) && !item.mac.contains(k) && !item.linux.contains(k) {
                return Err(format!("{k} is not a key Kairo can use"));
            }
        }
    }
    Ok(())
}

/// The menu bar again, with the keys as they are now. Only macOS has one.
pub fn refresh(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if let Err(e) = build(app).and_then(|m| app.set_menu(m)) {
        oculus::say_err!("could not change the menu's shortcuts: {e}");
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Go menu items: `go-<action>`, sent to the window in use as `menu-go`.
const GO_PREFIX: &str = "go-";
const HELP_ITEMS: &[(&str, &str)] = &[("guide", "Kairo Guide"), ("helpHere", "Help Here"), ("", ""), ("keyList", "Keyboard Shortcuts"), ("whatsNew", "What’s New")];
const GO_ITEMS: &[(&str, &str)] = &[
    ("back", "Back"),
    ("forward", "Forward"),
    ("", ""),
    ("definition", "Go to Definition"),
    ("references", "Find All References"),
    ("rename", "Rename Symbol…"),
    ("", ""),
    ("symbolsInFile", "Go to Symbol in File…"),
    ("symbolsInWorkspace", "Go to Symbol in Workspace…"),
    ("", ""),
    ("goToLine", "Go to Line…"),
    ("bracket", "Go to Bracket"),
];

/// Edit menu find items, sent like the Go menu's.
const FIND_ITEMS: &[(&str, &str)] = &[
    ("find", "Find…"),
    ("findReplace", "Find and Replace…"),
    ("findInFiles", "Find in Files…"),
    ("replaceHistory", "Replace History…"),
];

/// Session menu items, sent like the Go menu's. The three that have a key have it in a terminal only (in a
/// document ⇧⌘S is Save As): the page answers it there, and the menu shows none.
const SESSION_ITEMS: &[(&str, &str)] = &[
    ("quickConnect", "Quick Connect…"),
    ("newHost", "New SSH Host…"),
    ("syncHosts", "Sync with ~/.ssh/config Now"),
    ("", ""),
    ("debugConnect", "Connect with Debug…"),
    ("newTunnel", "New Tunnel…"),
    ("splitWith", "Split with…"),
    ("", ""),
    ("hostFiles", "Files of the Host"),
    ("macroList", "Library"),
    ("macroBar", "Macro or Query Bar"),
    ("broadcast", "Broadcast Input"),
    ("", ""),
    ("sessionLogs", "Session Logs"),
];

/// Tools menu items (the toolbox), sent like the Go menu's. Inspect and Tools…
/// are also keys the page handles; the rest act once, so they carry no key,
/// except Run Selection in Terminal.
const TOOLS_ITEMS: &[(&str, &str)] = &[
    ("inspect", "Inspect Value"),
    ("tools", "Tools…"),
    ("", ""),
    ("generate", "Generate…"),
    ("insertUuid", "Insert UUID"),
    ("insertNow", "Insert Current Time"),
    ("", ""),
    ("toggleInvisibles", "Show Invisible Characters"),
    ("regexChecker", "Regex Checker…"),
    ("", ""),
    ("runInTerminal", "Run Selection in Terminal"),
    ("runWhere", "Run In…"),
];

/// Linux's About dialog (owner, 2026-12-18: what Settings › About has, no copyright). macOS's panel
/// takes its text from the bundle's Credits.rtf (src-tauri/macos/Credits.rtf): centred, small, with a
/// link, and readable in dark mode, which plain-text credits are not.
const ABOUT_DESCRIPTION: &str = "Notes and logs, indexed and searched as you type.";
const ABOUT_WEBSITE: &str = "https://github.com/krosisrt/kairo";

pub fn build(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let cfg = app.try_state::<crate::commands::AppState>().map(|s| s.app_cfg.lock().unwrap().clone()).unwrap_or_default();
    let keys = Keys::read(cfg.shortcuts);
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
    let quit = MenuItem::with_id(app, QUIT_ID, format!("Quit {}", pkg.name), true, keys.of("quit"))?;
    let settings = MenuItem::with_id(app, SETTINGS_ID, "Settings…", true, keys.of("settings"))?;
    let new_window = MenuItem::with_id(app, NEW_WINDOW_ID, "New Window", true, keys.of("newWindow"))?;
    let new_document = MenuItem::with_id(app, NEW_DOCUMENT_ID, "New Document", true, keys.of("newDocument"))?;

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
            &MenuItem::with_id(app, format!("{GO_PREFIX}newTerminal"), "New Terminal", true, keys.of("newTerminal"))?,
            &MenuItem::with_id(app, format!("{GO_PREFIX}addFolder"), "Add Folder…", true, None::<&str>)?,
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
    for (action, label) in FIND_ITEMS {
        edit_menu.append(&MenuItem::with_id(app, format!("{GO_PREFIX}{action}"), *label, true, keys.of(action))?)?;
    }
    // Close Pane: the focused pane, when another is open (its documents first).
    let close_column = MenuItem::with_id(app, format!("{GO_PREFIX}closeColumn"), "Close Pane", true, None::<&str>)?;
    let show_hidden = CheckMenuItem::with_id(app, SHOW_HIDDEN_ID, "Show Hidden Files", true, cfg.show_hidden, keys.of("showHidden"))?;
    match app.try_state::<ShowHiddenItem>() {
        Some(item) => *item.0.lock().unwrap() = show_hidden.clone(),
        None => {
            app.manage(ShowHiddenItem(Mutex::new(show_hidden.clone())));
        }
    }
    let refresh = MenuItem::with_id(app, format!("{GO_PREFIX}refresh"), "Refresh Index", true, keys.of("refresh"))?;
    let view_menu = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &show_hidden,
            &refresh,
            &MenuItem::with_id(app, format!("{GO_PREFIX}indexUsage"), "Index Usage…", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &close_column,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;
    let go_menu = Submenu::new(app, "Go", true)?;
    for (action, label) in GO_ITEMS {
        if action.is_empty() {
            go_menu.append(&PredefinedMenuItem::separator(app)?)?;
        } else {
            go_menu.append(&MenuItem::with_id(app, format!("{GO_PREFIX}{action}"), *label, true, keys.of(action))?)?;
        }
    }
    let session_menu = Submenu::new(app, "Session", true)?;
    for (action, label) in SESSION_ITEMS {
        if action.is_empty() {
            session_menu.append(&PredefinedMenuItem::separator(app)?)?;
        } else {
            session_menu.append(&MenuItem::with_id(app, format!("{GO_PREFIX}{action}"), *label, true, None::<&str>)?)?;
        }
    }
    let tools_menu = Submenu::new(app, "Tools", true)?;
    for (action, label) in TOOLS_ITEMS {
        if action.is_empty() {
            tools_menu.append(&PredefinedMenuItem::separator(app)?)?;
        } else {
            tools_menu.append(&MenuItem::with_id(app, format!("{GO_PREFIX}{action}"), *label, true, keys.of(action))?)?;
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
    let help_menu = Submenu::new(app, "Help", true)?;
    for (action, label) in HELP_ITEMS {
        if action.is_empty() {
            help_menu.append(&PredefinedMenuItem::separator(app)?)?;
        } else {
            // F1 is the page's: in a terminal it goes to the program there.
            help_menu.append(&MenuItem::with_id(app, format!("{GO_PREFIX}{action}"), *label, true, None::<&str>)?)?;
        }
    }

    Menu::with_items(
        app,
        &[&app_menu, &file_menu, &edit_menu, &view_menu, &go_menu, &session_menu, &tools_menu, &window_menu, &help_menu],
    )
}

/// Tick (or untick) View › Show Hidden Files.
pub fn set_show_hidden_checked(app: &AppHandle, value: bool) {
    if let Some(item) = app.try_state::<ShowHiddenItem>() {
        let _ = item.0.lock().unwrap().set_checked(value);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_takes_its_keys_from_the_list() {
        let keys = Keys::read(BTreeMap::new());
        // As in 1.3.0's menu bar, but for the key that a new terminal took (PLAN §8).
        for (id, want) in [("back", "Ctrl+-"), ("forward", "Ctrl+Shift+-"), ("references", "Shift+F12"), ("goToLine", "Ctrl+G"), ("symbolsInWorkspace", "Alt+Cmd+T"), ("newTerminal", "Cmd+T"), ("runInTerminal", "Ctrl+Cmd+Enter"), ("showHidden", "Cmd+Shift+.")] {
            assert_eq!(keys.of(id), Some(want), "{id}");
        }
        assert_eq!(keys.of("generate"), None);
        for (id, _) in GO_ITEMS.iter().filter(|(id, _)| !id.is_empty()) {
            assert!(keys.of(id).is_some(), "{id} had a key");
        }
    }

    #[test]
    fn a_changed_key_is_the_menus_too() {
        let own = |id: &str, keys: &[&str]| (id.to_string(), OwnKeys { keys: Some(keys.iter().map(|k| k.to_string()).collect()), terminal: None });
        let map = BTreeMap::from([own("back", &["Cmd+ArrowLeft"]), own("refresh", &[]), own("find", &["Cmd++"])]);
        let keys = Keys::read(map);
        assert_eq!((keys.of("back"), keys.of("refresh"), keys.of("find"), keys.of("forward")), (Some("Cmd+ArrowLeft"), None, None, Some("Ctrl+Shift+-")));
        for k in ["F12", "Ctrl+-", "Cmd+Shift+\\", "Alt+Space", "Ctrl+Shift+Alt+Cmd+9"] {
            assert!(is_key(k), "{k}");
        }
        for k in ["", "+", "Cmd+", "Cmd++", "F13", "Hyper+A", "a", "Cmd+É"] {
            assert!(!is_key(k), "{k}");
        }
        assert!(check_keys(&BTreeMap::from([own("find", &["Ctrl+Shift+E"]), own("zoomIn", &["Cmd+="])])).is_ok());
        assert!(check_keys(&BTreeMap::from([own("nothing", &["F5"])])).is_err());
        assert!(check_keys(&BTreeMap::from([own("find", &["F99"])])).is_err());
    }
}
