//! The app's command line: `kairo list` and `kairo run`, the same binary as the window. The Linux
//! package also installs it under the name `skein`, which other programs know.
//!
//! They talk to the running app over its control socket (`skein::control`, SKEIN-2). Exit codes:
//! 0 done, 2 refused by the user, 3 Kairo not running, 4 unknown host or tab, 1 any other failure,
//! 64 a command line that is not understood.
//!
//! Anything else on the command line is not for here: files to open, or nothing, start the window.

use skein::control::{self, CallError, Request, Run};
use std::io::Write;

/// Exit code for a command line that is not understood (sysexits `EX_USAGE`).
pub const EXIT_USAGE: i32 = 64;

const HELP: &str = "\
Usage: kairo [<file>...]     open Kairo, and these files in it, for reading
       kairo list            the hosts and the open terminals, as JSON
       kairo run --tab new|<id> [--host <alias>] [--cwd <dir>] [--no-enter] -- <text>
                             run <text> in a new tab (a local shell, or one on <alias>)
                             or in an open one; Kairo asks first, except in a new local tab
                             or on a host set to run without asking
       kairo --new-window    a new window (starts Kairo if it is not running)
       kairo --version       print the version
       kairo --help          this text

A file called list: kairo ./list

Exit codes: 0 done, 1 failed, 2 refused in Kairo, 3 Kairo is not running,
4 no such host or tab, 64 usage.
";

/// What a command line asks for.
#[derive(Debug, PartialEq)]
enum Command {
    Version,
    Help,
    Call(Request),
    /// A new window in the running app, or the app itself when it is not running (SKEIN-19).
    NewWindow,
}

/// Whether these arguments are a command, not files to open.
pub fn is_command(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        Some("--version" | "-V" | "--help" | "-h" | "run") => true,
        Some("list") => args.len() == 1,
        // On Linux a second start reaches the running app by itself, this argument with it.
        Some("--new-window") => cfg!(not(target_os = "linux")),
        _ => false,
    }
}

/// Runs a command. `None`: nothing for here, start the window.
pub fn dispatch(version: &str, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Option<i32> {
    if !is_command(args) {
        return None;
    }
    let Some(socket) = control::socket_path() else {
        let _ = writeln!(err, "kairo: where its socket is has not been set");
        return Some(control::FAILED);
    };
    dispatch_to(&socket, version, args, out, err)
}

fn dispatch_to(socket: &std::path::Path, version: &str, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Option<i32> {
    let code = match parse(args) {
        Ok(Command::Version) => {
            let _ = writeln!(out, "Kairo {version}");
            0
        }
        Ok(Command::Help) => {
            let _ = out.write_all(HELP.as_bytes());
            0
        }
        Ok(Command::Call(req)) => call(socket, &req, out, err),
        // Not running: start it (its windows come back); running: a new window there.
        Ok(Command::NewWindow) => match control::call(socket, &Request::Window) {
            Err(CallError::NotRunning) => return None,
            Ok(resp) => resp.code,
            Err(CallError::Other(e)) => {
                let _ = writeln!(err, "kairo: {e}");
                control::FAILED
            }
        },
        Err(msg) => {
            let _ = writeln!(err, "kairo: {msg}\n\n{HELP}");
            EXIT_USAGE
        }
    };
    Some(code)
}

fn call(socket: &std::path::Path, req: &Request, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match control::call(socket, req) {
        Ok(resp) => {
            if let Some(e) = &resp.error {
                let _ = writeln!(err, "kairo: {e}");
            }
            if let (Request::List, Some(data)) = (req, &resp.data) {
                let _ = writeln!(out, "{data}");
            }
            resp.code
        }
        Err(CallError::NotRunning) => {
            let _ = writeln!(err, "kairo: Kairo is not running");
            control::NOT_RUNNING
        }
        Err(CallError::Other(e)) => {
            let _ = writeln!(err, "kairo: {e}");
            control::FAILED
        }
    }
}

fn parse(args: &[String]) -> Result<Command, String> {
    let (first, rest) = args.split_first().ok_or("no command")?;
    match first.as_str() {
        "--version" | "-V" => Ok(Command::Version),
        "--help" | "-h" => Ok(Command::Help),
        "--new-window" if rest.is_empty() => Ok(Command::NewWindow),
        "list" if rest.is_empty() => Ok(Command::Call(Request::List)),
        "list" => Err(format!("list takes no arguments, got '{}'", rest[0])),
        "run" => parse_run(rest).map(|r| Command::Call(Request::Run(r))),
        other => Err(format!("unknown command '{other}'")),
    }
}

fn parse_run(args: &[String]) -> Result<Run, String> {
    let (mut tab, mut host, mut cwd, mut enter) = (None, None, None, true);
    let mut it = args.iter();
    let mut text = None;
    fn value(it: &mut std::slice::Iter<'_, String>, name: &str) -> Result<String, String> {
        it.next().cloned().ok_or(format!("{name} needs a value"))
    }
    while let Some(a) = it.next() {
        match a.as_str() {
            "--tab" => tab = Some(value(&mut it, "--tab")?),
            "--host" => host = Some(value(&mut it, "--host")?),
            "--cwd" => cwd = Some(value(&mut it, "--cwd")?),
            "--no-enter" => enter = false,
            "--" => {
                text = Some(it.by_ref().cloned().collect::<Vec<_>>().join(" "));
                break;
            }
            other => return Err(format!("run: unknown option '{other}' (the text goes after --)")),
        }
    }
    let tab = tab.ok_or("run needs --tab new or --tab <id>")?;
    let text = text.ok_or("run needs the text after --")?;
    if text.trim().is_empty() {
        return Err("run: the text after -- is empty".into());
    }
    if tab != "new" && host.is_some() {
        return Err("run: --host goes with --tab new".into());
    }
    // A new shell here starts in the folder as the caller names it, from where the caller is. A host's
    // folders, and those from an open tab's own folder, are not ours to read.
    if tab == "new" && host.is_none() {
        cwd = cwd.map(|d| from_here(&d));
    }
    Ok(Run { tab, host, cwd, enter, text })
}

/// The folder written whole, without the `.` in it.
fn from_here(dir: &str) -> String {
    let whole = std::env::current_dir().unwrap_or_default().join(dir);
    whole.components().collect::<std::path::PathBuf>().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein::control::{Response, Server};
    use std::sync::{Arc, Mutex};

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    fn run_at(socket: &std::path::Path, args: &[&str]) -> (Option<i32>, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = dispatch_to(socket, "2.0.0", &strings(args), &mut out, &mut err);
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    fn run(args: &[&str]) -> (Option<i32>, String, String) {
        run_at(std::path::Path::new("/nonexistent/skein/control.sock"), args)
    }

    #[test]
    fn the_help_names_what_is_not_asked_about() {
        assert!(HELP.contains("local tab") && HELP.contains("set to run without asking"), "{HELP}");
    }

    #[test]
    fn files_and_nothing_open_the_window() {
        for args in [&[][..], &["a.log"], &["list", "b.log"], &["./run"], &["-psn_0_12345"], &["help"]] {
            assert!(!is_command(&strings(args)), "{args:?}");
        }
        assert!(is_command(&strings(&["list"])));
        assert!(is_command(&strings(&["run", "--tab", "new", "--", "ls"])));
        assert_eq!(is_command(&strings(&["--new-window"])), cfg!(not(target_os = "linux")));
    }

    #[test]
    fn version_and_help() {
        let (code, out, _) = run(&["--version"]);
        assert_eq!(code, Some(0));
        assert_eq!(out, "Kairo 2.0.0\n");
        assert!(run(&["-h"]).1.starts_with("Usage: kairo"));
    }

    #[test]
    fn usage_errors() {
        for args in [
            &["frobnicate"][..],
            &["list", "x"],
            &["run"],
            &["run", "--tab", "new"],
            &["run", "--tab", "new", "--", " "],
            &["run", "--", "ls"],
            &["run", "--tab", "3", "--host", "gitea", "--", "ls"],
            &["run", "--tab"],
            &["run", "--tab", "new", "ls"],
        ] {
            let (code, out, err) = run(args);
            assert_eq!(code, Some(EXIT_USAGE), "{args:?}");
            assert!(out.is_empty() && err.starts_with("kairo: "), "{args:?}: {err}");
        }
    }

    #[test]
    fn run_is_parsed() {
        let parsed = |a: &[&str]| parse(&strings(a)).unwrap();
        assert_eq!(
            parsed(&["run", "--tab", "new", "--host", "gitea", "--cwd", "/srv", "--no-enter", "--", "git", "status", "--short"]),
            Command::Call(Request::Run(Run {
                tab: "new".into(),
                host: Some("gitea".into()),
                cwd: Some("/srv".into()),
                enter: false,
                text: "git status --short".into(),
            }))
        );
        // A folder here is told whole: Kairo itself is somewhere else.
        let here = std::env::current_dir().unwrap();
        for (given, whole) in [(".", here.clone()), ("src", here.join("src")), ("/srv", "/srv".into())] {
            let Command::Call(Request::Run(r)) = parsed(&["run", "--tab", "new", "--cwd", given, "--", "ls"]) else { panic!() };
            assert_eq!(r.cwd.as_deref(), whole.to_str());
        }
        let Command::Call(Request::Run(r)) = parsed(&["run", "--tab", "3", "--cwd", "src", "--", "ls"]) else { panic!() };
        assert_eq!(r.cwd.as_deref(), Some("src"));
        // Everything after -- is text, options included; a multi-line argument stays whole.
        assert_eq!(
            parsed(&["run", "--tab", "7", "--", "echo a\necho b", "--tab"]),
            Command::Call(Request::Run(Run { tab: "7".into(), host: None, cwd: None, enter: true, text: "echo a\necho b --tab".into() }))
        );
    }

    #[test]
    fn not_running_is_3() {
        let (code, _, err) = run(&["list"]);
        assert_eq!(code, Some(control::NOT_RUNNING));
        assert!(err.contains("not running"));
        assert_eq!(run(&["run", "--tab", "new", "--", "ls"]).0, Some(control::NOT_RUNNING));
    }

    #[test]
    fn the_app_answers() {
        // A private folder of our own (src-tauri has no tempfile); removed at the end.
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("skein-cli-test-{}-{nanos}", std::process::id()));
        let sock = dir.join("skein").join("control.sock");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let _server = Server::start(
            &sock,
            Arc::new(move |req, _| {
                log.lock().unwrap().push(req.clone());
                match req {
                    Request::List => Response::ok(Some(serde_json::json!({ "api": 1, "tabs": [] }))),
                    Request::Run(r) if r.tab == "9" => Response::err(control::UNKNOWN, "no open tab 9"),
                    Request::Run(r) if r.host.as_deref() == Some("prod") => Response::err(control::REFUSED, "refused in Kairo"),
                    Request::Run(_) => Response::ok(None),
                    Request::Window => Response::ok(None),
                }
            }),
        )
        .unwrap();
        let (code, out, _) = run_at(&sock, &["list"]);
        assert_eq!((code, out.as_str()), (Some(0), "{\"api\":1,\"tabs\":[]}\n"));
        // SKEIN-19: a new window in the running app.
        assert_eq!(run_at(&sock, &["--new-window"]).0, Some(0));
        let (code, out, err) = run_at(&sock, &["run", "--tab", "new", "--", "ls"]);
        assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "", ""));
        let (code, _, err) = run_at(&sock, &["run", "--tab", "9", "--", "ls"]);
        assert_eq!((code, err.as_str()), (Some(control::UNKNOWN), "kairo: no open tab 9\n"));
        assert_eq!(run_at(&sock, &["run", "--tab", "new", "--host", "prod", "--", "ls"]).0, Some(control::REFUSED));
        assert_eq!(seen.lock().unwrap().len(), 5);
        drop(_server);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// SKEIN-19: the launcher's New Window starts Kairo when it is not running.
    #[test]
    fn new_window_starts_the_app_when_it_is_not_running() {
        let sock = std::env::temp_dir().join(format!("skein-cli-none-{}", std::process::id())).join("control.sock");
        assert_eq!(run_at(&sock, &["--new-window"]).0, None);
    }
}
