//! Run in Skein: text handed to Skein, the terminal app, through its command
//! line (`skein list`, `skein run`), never its control socket.
//!
//! Skein owns the trust decision. A new local tab runs at once. An open tab or
//! a remote host gets a sheet in Skein naming the host and showing the text,
//! so a page in Kairo can't run anything on a server without the user saying
//! so in Skein. The text goes as one argument after `--`, never through a
//! shell.

use serde::{Deserialize, Deserializer, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The `api` of `skein list` this Kairo speaks; Skein bumps it only for a
/// change Kairo can't follow.
pub const API: u64 = 1;

/// Skein's bundle id, for finding it on macOS when it isn't in /Applications.
#[cfg(target_os = "macos")]
const BUNDLE_ID: &str = "com.skein.desktop";

/// The error a run the user refused in Skein comes back with. The page says
/// nothing then: the user just said no.
pub const DECLINED: &str = "Declined in Skein.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SkeinHost {
    pub alias: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SkeinTab {
    #[serde(deserialize_with = "id_string")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub host: Option<String>,
}

/// A tab id may come as a number or a string.
fn id_string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Number(n) => Ok(n.to_string()),
        other => Err(serde::de::Error::custom(format!("tab id {other}"))),
    }
}

#[derive(Deserialize)]
struct ListOutput {
    api: u64,
    #[serde(default)]
    version: String,
    #[serde(default)]
    hosts: Vec<SkeinHost>,
    #[serde(default)]
    tabs: Vec<SkeinTab>,
}

/// What `skein list` says, for the Run in Skein menus.
#[derive(Debug, Default, Serialize)]
pub struct SkeinState {
    pub installed: bool,
    pub running: bool,
    pub hosts: Vec<SkeinHost>,
    pub tabs: Vec<SkeinTab>,
    /// Why the list couldn't be read (installed, but it failed).
    pub error: Option<String>,
}

/// Where to run: a new tab (`tab: "new"`), locally or on `host`, or a tab
/// already open in Skein (its id).
#[derive(Debug, Clone, Deserialize)]
pub struct SkeinTarget {
    pub tab: String,
    #[serde(default)]
    pub host: Option<String>,
}

impl SkeinTarget {
    pub fn new_local() -> Self {
        SkeinTarget { tab: "new".into(), host: None }
    }
}

/// Parse `skein list`'s output, refusing an interface this Kairo doesn't speak.
pub fn parse_list(stdout: &str) -> Result<(Vec<SkeinHost>, Vec<SkeinTab>), String> {
    let out: ListOutput = serde_json::from_str(stdout).map_err(|e| format!("Skein’s list didn’t parse: {e}"))?;
    if out.api != API {
        return Err(format!(
            "This Skein ({}) speaks interface {}, and this Kairo speaks {API}. Update the older of the two.",
            if out.version.is_empty() { "unknown version" } else { &out.version },
            out.api
        ));
    }
    Ok((out.hosts, out.tabs))
}

/// A value for `--tab` or `--host`: never empty, never taken for an option.
fn plain(value: &str, what: &str) -> Result<(), String> {
    if value.is_empty() || value.starts_with('-') || value.chars().any(char::is_control) {
        return Err(format!("Not a Skein {what}: “{value}”"));
    }
    Ok(())
}

/// The arguments of `skein run`. The start folder goes only to a new local
/// tab: an open tab has its own, and a remote host has none of ours.
pub fn run_args(target: &SkeinTarget, cwd: Option<&Path>, text: &str) -> Result<Vec<String>, String> {
    plain(&target.tab, "tab")?;
    let mut args = vec!["run".to_string(), "--tab".into(), target.tab.clone()];
    if let Some(host) = &target.host {
        plain(host, "host")?;
        args.extend(["--host".into(), host.clone()]);
    } else if target.tab == "new" {
        if let Some(dir) = cwd {
            args.extend(["--cwd".into(), dir.to_string_lossy().into_owned()]);
        }
    }
    args.extend(["--".into(), text.to_string()]);
    Ok(args)
}

/// What a `skein run` exit code means.
pub fn run_result(code: Option<i32>, stderr: &str) -> Result<(), String> {
    match code {
        Some(0) => Ok(()),
        Some(2) => Err(DECLINED.into()),
        Some(3) => Err("Skein isn’t running. Open it, then run this again.".into()),
        Some(4) => Err("Skein doesn’t have that host or tab any more.".into()),
        // 1: Skein says why (no prompt in time, a login question waiting, a
        // full-screen program in the tab, the sheet unanswered).
        _ => {
            let err = stderr.trim();
            Err(if err.is_empty() { "Skein didn’t run it.".into() } else { format!("Skein didn’t run it: {err}") })
        }
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// Skein's command-line binary, if Skein is installed.
pub fn binary() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut apps = vec![PathBuf::from("/Applications/Skein.app"), home_dir().join("Applications/Skein.app")];
        let found = |apps: &[PathBuf]| apps.iter().map(|a| a.join("Contents/MacOS/skein")).find(|p| p.is_file());
        if let Some(p) = found(&apps) {
            return Some(p);
        }
        // Anywhere else LaunchServices knows it.
        let query = format!("kMDItemCFBundleIdentifier == '{BUNDLE_ID}'");
        if let Ok(out) = Command::new("/usr/bin/mdfind").arg(query).stderr(Stdio::null()).output() {
            apps = String::from_utf8_lossy(&out.stdout).lines().map(PathBuf::from).collect();
        }
        found(&apps)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = home_dir;
        let paths = std::env::var_os("PATH")?;
        std::env::split_paths(&paths).map(|d| d.join("skein")).find(|p| p.is_file())
    }
}

/// Run `bin args…`, giving up (and killing it) after `limit`.
fn run_within(bin: &Path, args: &[String], limit: Duration) -> Result<(Option<i32>, String, String), String> {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn’t start Skein: {e}"))?;
    // Read both pipes as it runs, so a long answer can't fill one and stall it.
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_string(&mut s);
            }
            s
        })
    };
    let out = drain(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = drain(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Skein didn’t answer in time.".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => return Err(format!("Skein: {e}")),
        }
    };
    Ok((status.code(), out.join().unwrap_or_default(), err.join().unwrap_or_default()))
}

fn list_blocking() -> SkeinState {
    let Some(bin) = binary() else { return SkeinState::default() };
    let mut state = SkeinState { installed: true, ..Default::default() };
    match run_within(&bin, &["list".to_string()], Duration::from_secs(3)) {
        Ok((Some(0), out, _)) => match parse_list(&out) {
            Ok((hosts, tabs)) => {
                state.running = true;
                state.hosts = hosts;
                state.tabs = tabs;
            }
            Err(e) => state.error = Some(e),
        },
        Ok((Some(3), _, _)) => {}
        Ok((_, _, err)) => state.error = Some(format!("skein list failed: {}", err.trim())),
        Err(e) => state.error = Some(e),
    }
    state
}

/// Run `text` in Skein. `cwd` is where a new local tab starts.
pub fn run(target: &SkeinTarget, cwd: Option<&Path>, text: &str) -> Result<(), String> {
    let bin = binary().ok_or("Skein isn’t installed. Choose another terminal in Settings › Tools.")?;
    let args = run_args(target, cwd, text)?;
    bring_forward();
    // Long: Skein may be waiting for the user to answer its sheet. Skein gives
    // up on that after 10 minutes and says so (exit 1); this outlasts it.
    let (code, _, err) = run_within(&bin, &args, Duration::from_secs(660))?;
    run_result(code, &err)
}

/// Bring Skein to the front, so its tab or its sheet asking about a host or an
/// open tab is seen. `skein run` waits for that sheet, so this comes first.
/// macOS only; `open -b` activates the running Skein and starts no other.
fn bring_forward() {
    #[cfg(target_os = "macos")]
    let _ = Command::new("/usr/bin/open")
        .args(["-b", BUNDLE_ID])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Whether Skein is installed and running, with its hosts and open tabs.
#[tauri::command]
pub async fn skein_list() -> SkeinState {
    tauri::async_runtime::spawn_blocking(list_blocking).await.unwrap_or_default()
}

/// Start Skein (for "Open Skein" when it isn't running; the page then waits
/// for `skein list` and runs the text itself).
#[tauri::command]
pub fn open_skein() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let started = Command::new("/usr/bin/open").args(["-b", BUNDLE_ID]).status().map(|s| s.success());
    #[cfg(not(target_os = "macos"))]
    let started = {
        let bin = binary().ok_or("Skein isn’t installed.")?;
        Command::new(bin).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| true)
    };
    match started {
        Ok(true) => Ok(()),
        Ok(false) => Err("Skein didn’t start.".into()),
        Err(e) => Err(format!("Couldn’t start Skein: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_list_and_gates_on_the_api() {
        let json = r#"{"api":1,"version":"0.1.0",
            "hosts":[{"alias":"web1","group":"prod","label":"Web 1"},{"alias":"pi"}],
            "tabs":[{"id":7,"title":"zsh","host":null},{"id":"t-2","title":"logs","host":"web1"}]}"#;
        let (hosts, tabs) = parse_list(json).unwrap();
        assert_eq!(hosts.len(), 2);
        assert_eq!(hosts[1], SkeinHost { alias: "pi".into(), group: None, label: None });
        assert_eq!(tabs[0].id, "7");
        assert_eq!(tabs[1].host.as_deref(), Some("web1"));
        assert!(parse_list(r#"{"api":2,"version":"1.0.0"}"#).unwrap_err().contains("interface 2"));
        assert!(parse_list("not json").is_err());
    }

    #[test]
    fn run_args_put_the_text_after_a_double_dash() {
        let dir = Path::new("/w/app");
        assert_eq!(
            run_args(&SkeinTarget::new_local(), Some(dir), "ls -la").unwrap(),
            ["run", "--tab", "new", "--cwd", "/w/app", "--", "ls -la"]
        );
        // A remote host or an open tab gets no start folder of ours.
        let remote = SkeinTarget { tab: "new".into(), host: Some("web1".into()) };
        assert_eq!(run_args(&remote, Some(dir), "uptime").unwrap(), ["run", "--tab", "new", "--host", "web1", "--", "uptime"]);
        let open = SkeinTarget { tab: "7".into(), host: None };
        assert_eq!(run_args(&open, Some(dir), "--help").unwrap(), ["run", "--tab", "7", "--", "--help"]);
    }

    #[test]
    fn run_args_refuse_values_that_look_like_options() {
        assert!(run_args(&SkeinTarget { tab: "--no-enter".into(), host: None }, None, "x").is_err());
        assert!(run_args(&SkeinTarget { tab: "new".into(), host: Some("-oProxyCommand=x".into()) }, None, "x").is_err());
        assert!(run_args(&SkeinTarget { tab: "".into(), host: None }, None, "x").is_err());
    }

    #[test]
    fn exit_codes() {
        assert!(run_result(Some(0), "").is_ok());
        assert_eq!(run_result(Some(2), "").unwrap_err(), DECLINED);
        assert!(run_result(Some(3), "").unwrap_err().contains("isn’t running"));
        assert!(run_result(Some(4), "").unwrap_err().contains("any more"));
        assert!(run_result(Some(64), "usage: skein run").unwrap_err().contains("usage"));
        assert!(run_result(Some(1), "the tab is at a password prompt").unwrap_err().contains("password prompt"));
        assert!(run_result(None, "").is_err());
    }
}
