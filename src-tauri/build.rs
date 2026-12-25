fn main() {
    // Re-run if HEAD moves (new commit)
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/refs");

    // Inject BUILD_NUMBER = YYYYMMDD.<total git commit count>
    let commit_count = std::process::Command::new("git")
        .args(["rev-list", "--count", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "0".to_string());

    // YYYYMMDD from HEAD's commit date, in the committer's own time zone: the
    // same on every machine that builds the commit, and the date the release
    // commit's ui/src/version.ts APP_BUILD carries. (The build machine's clock
    // gave the Mac a day earlier than the release, across midnight UTC.)
    let date_str = std::process::Command::new("git")
        .args(["log", "-1", "--format=%cd", "--date=format:%Y%m%d"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or_else(|| "00000000".to_string());

    // CI's release job checks out the tagged commit alone (a shallow clone), where the count is 1
    // (Kairo 0.23.0 to 0.24.1 said "20261218.1"). There the release commit's own number,
    // ui/src/version.ts APP_BUILD, is the right one: the release steps set it to this same count.
    println!("cargo:rerun-if-changed=../ui/src/version.ts");
    let shallow = std::process::Command::new("git")
        .args(["rev-parse", "--is-shallow-repository"])
        .output()
        .ok()
        .is_some_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "true");
    let released = std::fs::read_to_string("../ui/src/version.ts").ok().and_then(|s| {
        s.lines()
            .find(|l| l.contains("APP_BUILD"))
            .and_then(|l| l.split('\'').nth(1))
            .map(str::to_string)
    });
    let build = match (shallow, released) {
        (true, Some(b)) => b,
        _ => format!("{date_str}.{commit_count}"),
    };
    println!("cargo:rustc-env=BUILD_NUMBER={build}");

    // Declaring the app's commands makes Tauri generate an `allow-<command>`
    // permission for each, and stops granting every command to every window:
    // capabilities/*.json now list exactly what each window may call.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_folders",
            "get_files",
            "search_files",
            "find_start",
            "find_cancel",
            "find_report",
            "write_find_report",
            "replace_plan",
            "replace_preview_file",
            "replace_apply",
            "replace_undo",
            "replace_history",
            "allow_replace_in",
            "rename_prepare",
            "apply_line_edits",
            "recipe_plan",
            "recipe_preview_file",
            "recipe_apply",
            "regex_check",
            "regex_engines",
            "file_symbols",
            "find_definitions",
            "find_references",
            "is_indexed_type",
            "workspace_symbols",
            "resolve_path_hint",
            "confirm_outside_file",
            "read_file_content",
            "follow_read",
            "open_workbook",
            "read_sheet",
            "workbook_place",
            "file_mtimes",
            "recent_files",
            "read_image",
            "save_file_content",
            "save_file_as",
            "save_bytes_as",
            "pick_directory",
            "pick_image",
            "import_legacy_grants",
            "open_external",
            "diff_files",
            "diff_texts",
            "reveal_in_finder",
            "open_with_default_app",
            "get_file_info",
            "create_new_file",
            "rename_fs_item",
            "copy_file",
            "delete_fs_item",
            "index_folder",
            "remove_folder",
            "set_folder_order",
            "reindex_all",
            "get_config",
            "set_config_value",
            "set_ignore_patterns",
            "index_usage",
            "index_usage_folder",
            "exclusion_preview",
            "set_allowed_extensions",
            "set_index_extensionless",
            "set_show_hidden",
            "set_check_updates",
            "update_check",
            "update_install",
            "update_restart",
            "update_system",
            "run_in_terminal",
            "list_terminals",
            "skein_list",
            "open_skein",
            "open_settings_window",
            "confirm_quit",
            "cancel_quit",
            "quit_app",
            "open_main_window",
            "drop_tab_outside",
            "backup_write",
            "backup_drop",
            "backup_drop_all",
            "backup_list",
            "apply_window_vibrancy",
            "set_window_material",
            "set_app_theme",
            "fonts_list",
            "schemes_list",
            "scheme_save",
            "scheme_delete",
            "scheme_pick_file",
            "themes_list",
            "theme_save",
            "theme_delete",
            "theme_pick_file",
            "theme_export",
            "scheme_export",
            "get_app_version",
            "take_handed_files",
        ]),
    ))
    .expect("failed to run tauri-build")
}
