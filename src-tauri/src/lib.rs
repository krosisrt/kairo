mod apt;
mod backups;
pub mod commands;
mod disk;
mod dock;
mod drawing;
mod fonts;
mod indexing;
mod labels;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod menu;
mod opened;
mod paths;
mod place;
mod schemes;
mod shell_command;
mod terminal;
mod updates;
mod windows;

pub use skein_gui_lib::answer_ssh;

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
    let context = tauri::generate_context!();
    // Before anything touches a file: which app this is, so where its files are.
    config::identify(&context.config().identifier);
    place::set(&context.config().identifier);

    // `kairo list` and `kairo run`, from other programs: the running app answers, no window here.
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let version = context.package_info().version.to_string();
    if let Some(code) = skein_gui_lib::cli::dispatch(&version, &args, &mut std::io::stdout(), &mut std::io::stderr()) {
        std::process::exit(code);
    }

    // Nothing here opens a file a database tab has open; the app's own databases only open to be read.
    if let Ok(dir) = config::data_dir() {
        skein_gui_lib::databases::keep_own(&dir);
    }
    oculus::database_file::set_guard(skein_gui_lib::databases::while_free);

    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    disk::return_large_buffers();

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
        // A command that ended in a tab one is not looking at.
        .plugin(tauri_plugin_notification::init())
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
        .plugin(tauri_plugin_window_state::Builder::default().with_state_flags(windows::saved_state()).with_denylist(&[drawing::LABEL]).build())
        .manage(AppState {
            conn: Mutex::new(conn),
            app_cfg: Mutex::new(app_cfg),
            policy,
        })
        .manage(labels::LabelStore::open())
        .manage(opened::Handed::default())
        .manage(drawing::Drawing::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                drawing::close_if_alone(window.app_handle(), Some(window.label()));
            }
        })
        .manage(updates::Updates::default())
        .setup(|app| {
            // The single writer of the index; then the watcher that feeds it.
            app.manage(indexing::start(app.handle().clone()));
            commands::start_watcher(app.handle().clone());

            // Document windows: every one that was open last time (or just
            // `main`). Created here rather than in tauri.conf.json so they all
            // come from the same builder.
            app.manage(windows::Session::load());
            app.manage(skein_gui_lib::import::Import::new(place::skein()));
            skein_gui_lib::manage(
                app.handle(),
                skein_gui_lib::windows::Windows { current: windows::current, all: windows::all, open: |app| windows::open_new(app, None), show: opened::show, may_read: |app, path| app.state::<AppState>().policy.check_read(path) },
            );
            for label in app.state::<windows::Session>().labels() {
                if let Err(e) = windows::build(app.handle(), &label, windows::WindowInit::default()) {
                    oculus::say_err!("could not open window {label}: {e}");
                }
            }
            skein_gui_lib::start(app.handle());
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
            commands::diff_texts,
            commands::reveal_in_finder,
            commands::open_with_default_app,
            commands::get_file_info,
            commands::create_new_file,
            commands::rename_fs_item,
            commands::copy_file,
            commands::delete_fs_item,
            labels::labels_state,
            labels::label_create,
            labels::label_update,
            labels::label_order,
            labels::label_delete,
            labels::label_files,
            labels::labels_missing,
            labels::label_file_find,
            labels::label_file_forget,
            commands::index_folder,
            commands::remove_folder,
            commands::set_folder_order,
            commands::reindex_all,
            commands::get_config,
            commands::set_ignore_patterns,
            commands::index_usage,
            commands::index_usage_folder,
            commands::exclusion_preview,
            commands::set_allowed_extensions,
            commands::set_index_extensionless,
            commands::set_show_hidden,
            commands::set_check_updates,
            commands::set_shortcuts,
            updates::update_check,
            updates::update_install,
            updates::update_restart,
            apt::update_system,
            terminal::run_in_terminal,
            terminal::list_terminals,
            commands::open_settings_window,
            commands::open_guide,
            commands::confirm_quit,
            commands::cancel_quit,
            commands::window_work,
            commands::transfers_ending,
            commands::take_drop,
            commands::quit_app,
            commands::open_main_window,
            commands::drop_tab_outside,
            drawing::draw_diagram,
            drawing::drawing_done,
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
            skein_gui_lib::about::about_info,
            skein_gui_lib::sessions::session_open,
            skein_gui_lib::sessions::session_write,
            skein_gui_lib::sessions::session_ack,
            skein_gui_lib::sessions::session_resize,
            skein_gui_lib::sessions::session_close,
            skein_gui_lib::sessions::session_hold,
            skein_gui_lib::sessions::session_attach,
            skein_gui_lib::sessions::session_release,
            skein_gui_lib::sessions::session_send_secret,
            skein_gui_lib::sessions::session_secret_stop,
            skein_gui_lib::sessions::debug_read,
            skein_gui_lib::prompts::askpass_answer,
            skein_gui_lib::prompts::askpass_waiting,
            skein_gui_lib::prompts::secrets_status,
            skein_gui_lib::prompts::secret_set,
            skein_gui_lib::prompts::secret_delete,
            skein_gui_lib::prompts::secret_exists,
            skein_gui_lib::prompts::secrets_names,
            shell_command::shell_command_status,
            shell_command::shell_command_install,
            shell_command::shell_command_remove,
            skein_gui_lib::sshwrite::ssh_write_status,
            skein_gui_lib::sshwrite::ssh_write_enable,
            skein_gui_lib::sshwrite::ssh_plan_add,
            skein_gui_lib::sshwrite::ssh_plan_edit,
            skein_gui_lib::sshwrite::ssh_apply,
            skein_gui_lib::sshwrite::ssh_plan_drop,
            skein_gui_lib::sshwrite::ssh_plan_write,
            skein_gui_lib::sshwrite::ssh_plan_put_back,
            skein_gui_lib::sshwrite::ssh_plan_remove,
            skein_gui_lib::connections::conn_create,
            skein_gui_lib::connections::conn_update,
            skein_gui_lib::connections::conn_move,
            skein_gui_lib::connections::conn_follow,
            skein_gui_lib::connections::folder_create,
            skein_gui_lib::connections::folder_rename,
            skein_gui_lib::connections::folder_order,
            skein_gui_lib::connections::folder_delete,
            skein_gui_lib::connections::conn_delete,
            skein_gui_lib::connections::conn_resolve,
            skein_gui_lib::connections::conn_recents,
            skein_gui_lib::connections::store_info,
            skein_gui_lib::connections::store_sync_now,
            skein_gui_lib::connections::store_export,
            skein_gui_lib::connections::store_import,
            skein_gui_lib::import::skein_offer,
            skein_gui_lib::import::skein_look,
            skein_gui_lib::import::skein_take,
            skein_gui_lib::import::skein_take_secret,
            skein_gui_lib::sessions::log_root,
            skein_gui_lib::hosts::hosts_list,
            skein_gui_lib::hosts::host_effective,
            skein_gui_lib::hosts::host_routes,
            skein_gui_lib::hosts::host_settings,
            skein_gui_lib::hosts::host_setting_set,
            skein_gui_lib::hosts::group_setting_set,
            skein_gui_lib::hosts::rules_list,
            skein_gui_lib::hosts::rules_save,
            skein_gui_lib::hosts::host_macros,
            skein_gui_lib::hosts::pinned_set,
            skein_gui_lib::appearance::appearance_settings,
            skein_gui_lib::appearance::defaults_setting_set,
            skein_gui_lib::appearance::app_setting_set,
            skein_gui_lib::control::control_reply,
            skein_gui_lib::control::control_take,
            skein_gui_lib::macrofiles::macros_list,
            skein_gui_lib::macrofiles::macro_save,
            skein_gui_lib::macrofiles::macro_delete,
            skein_gui_lib::macrofiles::aliases_save,
            skein_gui_lib::macrofiles::macro_import,
            skein_gui_lib::macrofiles::macro_export,
            skein_gui_lib::macrofiles::macro_test,
            skein_gui_lib::macrofiles::macros_starter,
            skein_gui_lib::macrofiles::macros_add_starter,
            skein_gui_lib::files::files_open,
            skein_gui_lib::files::files_list,
            skein_gui_lib::files::files_canonical,
            skein_gui_lib::files::files_mkdir,
            skein_gui_lib::files::files_rename,
            skein_gui_lib::files::files_remove,
            skein_gui_lib::files::files_close,
            skein_gui_lib::files::files_upload,
            skein_gui_lib::files::files_upload_pick,
            skein_gui_lib::files::files_download,
            skein_gui_lib::files::files_stop,
            skein_gui_lib::files::files_reveal,
            skein_gui_lib::localpaths::local_paths,
            skein_gui_lib::localpaths::local_show,
            skein_gui_lib::localpaths::local_open,
            skein_gui_lib::files::files_drag_out,
            skein_gui_lib::files::files_download_dir,
            skein_gui_lib::files::files_choose_download_dir,
            skein_gui_lib::files::files_osc7_setup,
            skein_gui_lib::logs::logs_open_session,
            skein_gui_lib::logs::logs_hosts,
            skein_gui_lib::logs::logs_sessions,
            skein_gui_lib::logs::logs_recording,
            skein_gui_lib::logs::logs_open_text,
            skein_gui_lib::logs::logs_reveal,
            skein_gui_lib::logs::logs_delete,
            skein_gui_lib::tunnels::tunnels_list,
            skein_gui_lib::tunnels::tunnel_save,
            skein_gui_lib::tunnels::tunnel_delete,
            skein_gui_lib::tunnels::tunnel_start,
            skein_gui_lib::tunnels::tunnel_stop,
            skein_gui_lib::tunnels::tunnels_launch,
            skein_gui_lib::databases::db_open,
            skein_gui_lib::databases::db_check,
            skein_gui_lib::databases::db_read,
            skein_gui_lib::databases::db_waits,
            skein_gui_lib::databases::db_unlock,
            skein_gui_lib::databases::db_lock,
            skein_gui_lib::databases::db_write,
            skein_gui_lib::databases::db_commit,
            skein_gui_lib::databases::db_roll_back,
            skein_gui_lib::databases::db_export,
            skein_gui_lib::databases::db_progress,
            skein_gui_lib::databases::db_stop,
            skein_gui_lib::databases::db_schemas,
            skein_gui_lib::databases::db_objects,
            skein_gui_lib::databases::db_find,
            skein_gui_lib::databases::db_structure,
            skein_gui_lib::databases::db_keys,
            skein_gui_lib::databases::db_relations,
            skein_gui_lib::databases::db_page,
            skein_gui_lib::databases::db_names,
            skein_gui_lib::databases::db_columns,
            skein_gui_lib::databases::db_ended,
            skein_gui_lib::databases::db_close,
            skein_gui_lib::databases::db_test,
            skein_gui_lib::databases::db_pick_file,
            skein_gui_lib::databases::db_keep,
            skein_gui_lib::databases::db_has_password,
            skein_gui_lib::databases::db_history,
            skein_gui_lib::databases::db_history_clear,
            skein_gui_lib::queries::queries_list,
            skein_gui_lib::queries::query_save,
            skein_gui_lib::queries::query_save_text,
            skein_gui_lib::queries::query_delete,
        ])
        .build(context)
        .expect("error while building oculus")
        .run(|app, event| {
            // A save or a backup that is still being written is not cut short.
            if let tauri::RunEvent::Exit = event {
                disk::finish();
                // Every session's log is finished, and tunnels end with the app.
                skein_gui_lib::stop(app);
            }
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
