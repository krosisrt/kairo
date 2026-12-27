//! Every command the app registers must also be in build.rs's manifest (so
//! Tauri generates its permission) and be granted to some window. A command
//! missing from either is refused at run time with "not allowed", which no
//! other test sees.

use std::path::Path;

fn read(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The `module::name` entries of the invoke_handler in src/lib.rs (`commands::`, `terminal::`).
fn registered() -> Vec<String> {
    let lib = read("src/lib.rs");
    let start = lib.find("generate_handler![").expect("generate_handler! in src/lib.rs");
    let end = start + lib[start..].find(']').expect("end of generate_handler!");
    lib[start..end]
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter_map(|t| t.rsplit_once("::").map(|(_, name)| name.to_string()))
        .collect()
}

/// The drawing window runs Mermaid and PlantUML on text from documents: it may hand back a drawing and
/// nothing else, and no other window may pretend to be it.
#[test]
fn the_drawing_window_has_one_command() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        let cap: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let list = |k: &str| cap[k].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>();
        if cap["identifier"] == "drawing" {
            assert_eq!(list("windows"), ["drawing"]);
            assert_eq!(list("permissions"), ["allow-drawing-done"]);
        } else {
            assert!(!list("windows").iter().any(|w| w == "drawing" || w.starts_with('*')), "{path:?}");
            assert!(!list("permissions").iter().any(|p| p == "allow-drawing-done"), "{path:?}");
        }
    }
}

#[test]
fn every_command_has_a_permission_and_a_grant() {
    let build = read("build.rs");
    let caps: String = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities"))
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    let cmds = registered();
    assert!(cmds.len() > 10, "found too few commands: {cmds:?}");
    let mut missing = Vec::new();
    for c in &cmds {
        if !build.contains(&format!("\"{c}\"")) {
            missing.push(format!("{c}: not in build.rs's command list"));
        }
        let grant = format!("\"allow-{}\"", c.replace('_', "-"));
        if !caps.contains(&grant) {
            missing.push(format!("{c}: no capability grants {grant}"));
        }
    }
    assert!(missing.is_empty(), "commands the app would refuse:\n{}", missing.join("\n"));
}

/// What the settings window has of the sessions half: its pages' own, and nothing that opens a
/// session or reads a host's files. A secret can be stored and deleted there; no command gives one back.
const SETTINGS_SHARE: &[&str] = &[
    "macros_list",
    "macros_starter",
    "macros_add_starter",
    "macro_save",
    "macro_delete",
    "macro_test",
    "macro_import",
    "macro_export",
    "aliases_save",
    // Their keys only matter to Settings › Shortcuts.
    "queries_list",
    "rules_list",
    "rules_save",
    "appearance_settings",
    "app_setting_set",
    "defaults_setting_set",
    "about_info",
    "files_download_dir",
    "files_choose_download_dir",
    "hosts_list",
    "ssh_write_status",
    "ssh_write_enable",
    "store_info",
    "store_sync_now",
    "store_export",
    "store_import",
    "skein_look",
    "skein_take",
    "skein_take_secret",
    "secrets_status",
    "secret_set",
    "secret_exists",
    "secret_delete",
    "secrets_names",
];

/// All of the sessions half, for the main windows only but for the settings window's share: the
/// drawing window runs text from documents.
#[test]
fn the_sessions_commands_are_for_the_main_windows() {
    let own = read("../skein/src-tauri/src/lib.rs");
    let start = own.find("generate_handler![").unwrap();
    let kairo = registered();
    let cap: serde_json::Value = serde_json::from_str(&read("capabilities/sessions.json")).unwrap();
    assert_eq!(cap["windows"], serde_json::json!(["main", "main-*"]));
    let (settings, drawing) = (read("capabilities/settings.json"), read("capabilities/drawing.json"));
    let mut found = 0;
    for path in own[start..].split(']').next().unwrap().split(',').map(str::trim) {
        let Some((_, name)) = path.trim_start_matches("generate_handler![").trim().rsplit_once("::") else { continue };
        found += 1;
        assert!(kairo.iter().any(|k| k == name), "{name} is not registered");
        let grant = format!("allow-{}", name.replace('_', "-"));
        assert!(cap["permissions"].as_array().unwrap().iter().any(|p| p == grant.as_str()), "{grant}");
        let quoted = format!("\"{grant}\"");
        assert!(!drawing.contains(&quoted), "{grant} is granted to the drawing window");
        assert_eq!(settings.contains(&quoted), SETTINGS_SHARE.contains(&name), "{grant} in the settings window");
    }
    assert!(found > 100, "found too few of the sessions' commands: {found}");
}
