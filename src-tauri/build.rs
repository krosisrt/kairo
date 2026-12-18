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

    println!("cargo:rustc-env=BUILD_NUMBER={date_str}.{commit_count}");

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
            "file_mtimes",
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
            "set_allowed_extensions",
            "set_index_extensionless",
            "set_show_hidden",
            "set_check_updates",
            "update_check",
            "update_install",
            "update_restart",
            "run_in_terminal",
            "list_terminals",
            "skein_list",
            "open_skein",
            "open_settings_window",
            "confirm_quit",
            "cancel_quit",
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
