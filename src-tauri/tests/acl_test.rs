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
