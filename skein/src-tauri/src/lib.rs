//! Skein's half of the app, as a library: its commands, and the state and threads behind them
//! (docs/DESIGN.md §3). Everything that does not need a window lives in the `skein` crate. Kairo's
//! app (`src-tauri/` at the top of the repo) links it. It says where things are kept
//! ([`paths`]), registers its commands and calls [`manage`], [`start`],
//! [`stop`] and, for a window that has closed, [`windows::closed`].

pub mod about;
pub mod appearance;
pub mod cli;
pub mod connections;
pub mod control;
pub mod databases;
pub mod dragout;
pub mod files;
pub mod hosts;
pub mod import;
pub mod localpaths;
pub mod logs;
pub mod macrofiles;
pub mod prompts;
pub mod queries;
pub mod sessions;
pub mod sshwrite;
pub mod tunnels;
pub mod windows;

/// Where its files, keychain entries and sockets are: the app sets it first.
pub use skein::paths;
/// Run by ssh as SSH_ASKPASS: answers one prompt through the running app. `None`: this is no such run.
pub use skein::askpass::helper_main as answer_ssh;

use sessions::Sessions;
use skein::logging::{retention, LogConfig};
use std::collections::HashSet;
use tauri::{AppHandle, Manager};
use windows::Windows;

/// Removes old logs (DESIGN §10) at start and then hourly, keeping open sessions' files.
fn start_retention(app: &tauri::AppHandle) {
    let handle = app.clone();
    std::thread::Builder::new()
        .name("log-retention".into())
        .spawn(move || loop {
            let state = handle.state::<Sessions>();
            if let Some(cfg) = &state.log_cfg {
                let open: HashSet<_> = state.open_log_files().into_iter().collect();
                match retention::prune(&cfg.root, &retention::Retention::default(), &open, std::time::SystemTime::now()) {
                    Ok(r) if r.removed > 0 => eprintln!("skein: removed {} old log files ({} bytes)", r.removed, r.freed),
                    Ok(_) => {}
                    Err(e) => eprintln!("skein: log retention failed: {e}"),
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(3600));
        })
        .expect("could not start the log retention thread");
}

/// The state the commands use. Before the first window opens.
pub fn manage(app: &AppHandle, windows: Windows) {
    app.manage(Sessions::new(LogConfig::default_root().map(LogConfig::with_root)));
    app.manage(hosts::Hosts::new());
    app.manage(prompts::Prompts::default());
    app.manage(sshwrite::Plans::default());
    app.manage(control::Control::default());
    app.manage(tunnels::Tunnels::default());
    app.manage(files::Files::default());
    app.manage(databases::Databases::default());
    app.manage(windows);
}

/// What runs beside the windows, once they are there.
pub fn start(app: &AppHandle) {
    start_retention(app);
    // An old macros.toml becomes one file per macro (SKEIN-13), before the watch starts.
    app.state::<hosts::Hosts>().split_macros();
    // The starter macros, there from the first run (SKEIN-38).
    macrofiles::seed_starter(app);
    hosts::start_watching(app);
    hosts::refresh_routes(app);
    prompts::start(app);
    // `list` and `run` from other programs (SKEIN-2).
    control::start(app);
}

/// On the way out: every open session's log is finished, and tunnels end with the app (owner,
/// 2026-12-13, SKEIN-23).
pub fn stop(app: &AppHandle) {
    app.state::<Sessions>().shutdown_all();
    app.state::<tunnels::Tunnels>().shutdown_all();
    app.state::<files::Files>().shutdown_all(app);
    app.state::<databases::Databases>().shutdown_all();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All of them, as the app will register them: compiled here, so that none rots until then.
    #[test]
    fn every_command_can_be_registered() {
        let _handler: Box<dyn Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool> = Box::new(tauri::generate_handler![
            about::about_info,
            sessions::session_open,
            sessions::session_write,
            sessions::session_ack,
            sessions::session_resize,
            sessions::session_close,
            sessions::session_hold,
            sessions::session_attach,
            sessions::session_release,
            sessions::session_send_secret,
            sessions::session_secret_stop,
            sessions::debug_read,
            prompts::askpass_answer,
            prompts::askpass_waiting,
            prompts::secrets_status,
            prompts::secret_set,
            prompts::secret_delete,
            prompts::secret_exists,
            prompts::secrets_names,
            sshwrite::ssh_write_status,
            sshwrite::ssh_write_enable,
            sshwrite::ssh_plan_add,
            sshwrite::ssh_plan_edit,
            sshwrite::ssh_apply,
            sshwrite::ssh_plan_drop,
            sshwrite::ssh_plan_write,
            sshwrite::ssh_plan_put_back,
            sshwrite::ssh_plan_remove,
            connections::conn_create,
            connections::conn_update,
            connections::conn_move,
            connections::conn_follow,
            connections::folder_create,
            connections::folder_rename,
            connections::folder_order,
            connections::folder_delete,
            connections::conn_delete,
            connections::conn_resolve,
            connections::conn_recents,
            connections::store_info,
            connections::store_sync_now,
            connections::store_export,
            connections::store_import,
            import::skein_offer,
            import::skein_look,
            import::skein_take,
            import::skein_take_secret,
            sessions::log_root,
            hosts::hosts_list,
            hosts::host_effective,
            hosts::host_routes,
            hosts::host_settings,
            hosts::host_setting_set,
            hosts::group_setting_set,
            hosts::rules_list,
            hosts::rules_save,
            hosts::host_macros,
            hosts::pinned_set,
            appearance::appearance_settings,
            appearance::defaults_setting_set,
            appearance::app_setting_set,
            control::control_reply,
            control::control_take,
            macrofiles::macros_list,
            macrofiles::macro_save,
            macrofiles::macro_delete,
            macrofiles::aliases_save,
            macrofiles::macro_import,
            macrofiles::macro_export,
            macrofiles::macro_test,
            macrofiles::macros_starter,
            macrofiles::macros_add_starter,
            files::files_open,
            files::files_list,
            files::files_canonical,
            files::files_mkdir,
            files::files_rename,
            files::files_remove,
            files::files_close,
            files::files_upload,
            files::files_upload_pick,
            files::files_download,
            files::files_stop,
            files::files_reveal,
            localpaths::local_paths,
            localpaths::local_show,
            localpaths::local_open,
            files::files_drag_out,
            files::files_download_dir,
            files::files_choose_download_dir,
            files::files_osc7_setup,
            logs::logs_open_session,
            logs::logs_hosts,
            logs::logs_sessions,
            logs::logs_recording,
            logs::logs_open_text,
            logs::logs_reveal,
            logs::logs_delete,
            tunnels::tunnels_list,
            tunnels::tunnel_save,
            tunnels::tunnel_delete,
            tunnels::tunnel_start,
            tunnels::tunnel_stop,
            tunnels::tunnels_launch,
            databases::db_open,
            databases::db_check,
            databases::db_read,
            databases::db_waits,
            databases::db_unlock,
            databases::db_lock,
            databases::db_write,
            databases::db_commit,
            databases::db_roll_back,
            databases::db_export,
            databases::db_progress,
            databases::db_stop,
            databases::db_schemas,
            databases::db_objects,
            databases::db_find,
            databases::db_structure,
            databases::db_relations,
            databases::db_page,
            databases::db_names,
            databases::db_columns,
            databases::db_ended,
            databases::db_close,
            databases::db_test,
            databases::db_pick_file,
            databases::db_keep,
            databases::db_has_password,
            databases::db_history,
            databases::db_history_clear,
            queries::queries_list,
            queries::query_save,
            queries::query_save_text,
            queries::query_delete,
        ]);
    }
}
