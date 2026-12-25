mod apt;
mod backups;
pub mod commands;
mod dock;
mod fonts;
mod indexing;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod menu;
mod opened;
mod paths;
mod schemes;
mod skein;
mod terminal;
mod updates;
mod windows;

use commands::AppState;
use oculus::{config, db, AppConfig};
use paths::PathPolicy;
use std::sync::Mutex;
use tauri::Manager;

/// Whether a webview may navigate to `url`: only the app's own pages. Links in
/// rendered documents are opened externally by the UI; this stops anything
/// that slips past it from replacing the app with a remote page.
fn is_app_url(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" | "about" => true,
        "http" | "https" => {
            url.host_str() == Some("tauri.localhost")
                // The Vite dev server.
                || cfg!(debug_assertions) && matches!(url.host_str(), Some("localhost" | "127.0.0.1"))
        }
        _ => false,
    }
}

fn indexed_roots(conn: &rusqlite::Connection) -> Vec<String> {
    conn.prepare("SELECT path FROM indexed_folders")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| row.get::<_, String>(0))
                .map(|rows| rows.filter_map(|r| r.ok()).collect())
        })
        .unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db_path = config::db_path().expect("Failed to resolve DB path");
    let conn = db::open(&db_path).expect("Failed to open database");
    let app_cfg = AppConfig::load_or_default();
    let policy = PathPolicy::new(indexed_roots(&conn), &app_cfg.granted_paths)
        .with_read_grants(&app_cfg.read_granted_paths);

    let builder = tauri::Builder::default();
    // Linux: a second launch reaches this one instead (registered first, as the
    // plugin requires). `--new-window` is the launcher's "New Window" action
    // (linux/kairo.desktop); starting Kairo again brings it forward, and the
    // files it names (`kairo a.log`, a file manager's Open With) open read-only.
    #[cfg(target_os = "linux")]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
        let files = opened::files_in_args(argv.iter().skip(1).cloned(), std::path::Path::new(&cwd));
        if files.is_empty() {
            windows::second_launch(app, argv.iter().any(|a| a == "--new-window"));
        } else {
            opened::hand(app, files);
        }
    }));

    // The menu bar is macOS's. On Linux it would be a row inside the window: there the page has the
    // same menu behind a button in its header (theme-kit STYLE.md, "The menu on Linux"; OCU-65).
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::build);
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // New versions from the GitHub releases (updates.rs); its settings are in tauri.conf.json.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("navigation-guard")
                .on_navigation(|_webview, url| is_app_url(url))
                .build(),
        )
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        // Restores the main window's size/position from the last session and
        // saves it on exit. Registered before setup so the restore applies to
        // the window declared in tauri.conf.json.
        .plugin(tauri_plugin_window_state::Builder::default().with_state_flags(windows::saved_state()).build())
        .manage(AppState {
            conn: Mutex::new(conn),
            app_cfg: Mutex::new(app_cfg),
            policy,
        })
        .manage(opened::Handed::default())
        .manage(updates::Updates::default())
        .setup(|app| {
            // The single writer of the index; then the watcher that feeds it.
            app.manage(indexing::start(app.handle().clone()));
            commands::start_watcher(app.handle().clone());

            // Document windows: every one that was open last time (or just
            // `main`). Created here rather than in tauri.conf.json so they all
            // come from the same builder.
            app.manage(windows::Session::load());
            for label in app.state::<windows::Session>().labels() {
                if let Err(e) = windows::build(app.handle(), &label, windows::WindowInit::default()) {
                    oculus::say_err!("could not open window {label}: {e}");
                }
            }
            // The Dock icon's menu: New Window (macOS; nothing elsewhere).
            dock::install(app.handle());

            // Files handed over before now (macOS), or named on the command line
            // (Linux: `kairo a.log` starting Kairo): read-only, in the front window.
            opened::flush_early(app.handle());
            #[cfg(not(target_os = "macos"))]
            if let Ok(cwd) = std::env::current_dir() {
                opened::hand(app.handle(), opened::files_in_args(std::env::args().skip(1), &cwd));
            }

            // Re-index on launch (changes made while the app was closed) and
            // every five minutes as a safety net for what the watcher misses
            // (network drives, rapid batch writes) — once for the whole app,
            // not once per window.
            // A database from before the substring index: fill it in the background.
            {
                let state = app.state::<AppState>();
                let conn = state.conn.lock().unwrap();
                let worker = app.state::<indexing::IndexWorker>();
                if !db::substring_index_ready(&conn) {
                    worker.submit(indexing::Job::BuildSubstringIndex);
                }
                // The word index's new form, after schema v7.
                if !db::word_index_ready(&conn) {
                    worker.submit(indexing::Job::RebuildWordIndex);
                }
                // And the definitions index, after schema v6.
                if !db::symbol_index_ready(&conn) {
                    worker.submit(indexing::Job::BuildSymbolIndex);
                }
            }

            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                handle.state::<indexing::IndexWorker>().submit(indexing::Job::All);
                std::thread::sleep(std::time::Duration::from_secs(300));
            });

            // A new version, looked for after launch and once a day (macOS: the releases are
            // built for Apple silicon Macs only).
            #[cfg(target_os = "macos")]
            updates::start_background_checks(app.handle().clone());
            // Linux: the system installs a new version (apt.rs); the windows only say that one waits.
            #[cfg(target_os = "linux")]
            apt::start_background_checks(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_folders,
            commands::get_files,
            commands::search_files,
            commands::find_start,
            commands::regex_check,
            commands::regex_engines,
            commands::find_cancel,
            commands::find_report,
            commands::write_find_report,
            commands::replace_plan,
            commands::replace_preview_file,
            commands::replace_apply,
            commands::replace_undo,
            commands::replace_history,
            commands::allow_replace_in,
            commands::rename_prepare,
            commands::apply_line_edits,
            commands::recipe_plan,
            commands::recipe_preview_file,
            commands::recipe_apply,
            commands::file_symbols,
            commands::find_definitions,
            commands::find_references,
            commands::is_indexed_type,
            commands::workspace_symbols,
            commands::resolve_path_hint,
            commands::confirm_outside_file,
            commands::read_file_content,
            commands::follow_read,
            commands::open_workbook,
            commands::read_sheet,
            commands::workbook_place,
            commands::file_mtimes,
            commands::recent_files,
            commands::read_image,
            commands::save_file_content,
            commands::save_file_as,
            commands::save_bytes_as,
            commands::pick_directory,
            commands::pick_image,
            commands::import_legacy_grants,
            commands::open_external,
            commands::diff_files,
            commands::diff_texts,
            commands::reveal_in_finder,
            commands::open_with_default_app,
            commands::get_file_info,
            commands::create_new_file,
            commands::rename_fs_item,
            commands::copy_file,
            commands::delete_fs_item,
            commands::index_folder,
            commands::remove_folder,
            commands::set_folder_order,
            commands::reindex_all,
            commands::get_config,
            commands::set_config_value,
            commands::set_ignore_patterns,
            commands::index_usage,
            commands::index_usage_folder,
            commands::exclusion_preview,
            commands::set_allowed_extensions,
            commands::set_index_extensionless,
            commands::set_show_hidden,
            commands::set_check_updates,
            updates::update_check,
            updates::update_install,
            updates::update_restart,
            apt::update_system,
            terminal::run_in_terminal,
            terminal::list_terminals,
            skein::skein_list,
            skein::open_skein,
            commands::open_settings_window,
            commands::confirm_quit,
            commands::cancel_quit,
            commands::quit_app,
            commands::open_main_window,
            commands::drop_tab_outside,
            backups::backup_write,
            backups::backup_drop,
            backups::backup_drop_all,
            backups::backup_list,
            commands::apply_window_vibrancy,
            commands::set_window_material,
            commands::set_app_theme,
            fonts::fonts_list,
            schemes::schemes_list,
            schemes::scheme_save,
            schemes::scheme_delete,
            schemes::scheme_pick_file,
            schemes::themes_list,
            schemes::theme_save,
            schemes::theme_delete,
            schemes::theme_pick_file,
            schemes::theme_export,
            schemes::scheme_export,
            commands::get_app_version,
            opened::take_handed_files,
        ])
        .build(tauri::generate_context!())
        .expect("error while building oculus")
        .run(|app, event| {
            // Install and Restart (OCU-56): the new version starts, in front. This runs after the
            // plugins' exit events, so the window-state plugin has saved.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Exit = event {
                if app.state::<windows::Session>().restarting() {
                    windows::relaunch(app);
                }
            }
            // Clicking the Dock icon with no document window open (only
            // Settings, say) brings the last one back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                if windows::current(app).is_none() {
                    let label = app.state::<windows::Session>().labels().into_iter().next().unwrap_or_else(|| "main".into());
                    let _ = windows::build(app, &label, windows::WindowInit::default());
                }
            }
            // Files another app hands over (Finder's Open With, `open -a Kairo a.log`,
            // Skein's Open Logs in Kairo), while running or as what started Kairo.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &event {
                opened::hand(app, opened::files_in_urls(urls));
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}
