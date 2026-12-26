//! Text to run in a terminal of this app, from outside it: a note's Run (docs/one-app/PLAN.md §7),
//! and `list` and `run` from other programs over the control socket (SKEIN-2; `skein::control` has
//! the protocol). The tabs live in the windows, so this asks one of them (`control-list`,
//! `control-run` events) and waits for its `control_reply`, as login prompts do.
//!
//! What is decided here, before a window sees anything: the host is one the app knows (else exit
//! 4), `--host` only with a new tab, the text is not empty, the open tab is open, and **whether the
//! user is asked first** ([`asks`]): never for a new local tab, always for an open tab or a host,
//! unless the host's own `run_without_asking` is set. The page only shows the sheet it is told to.

use serde::Serialize;
pub use skein::control::has_keys;
use skein::control::{self, Request, Response, Run, Server};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::hosts::Hosts;
use crate::sessions::Sessions;

/// How long `skein list` waits for the window.
const LIST_TIMEOUT: Duration = Duration::from_secs(5);
/// How long `skein run` waits: the sheet waits for the user, then a new tab for its prompt.
const RUN_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct Control {
    next: AtomicU64,
    pending: Mutex<HashMap<u64, Sender<Response>>>,
    server: Mutex<Option<Server>>,
}

/// Who wants the text run.
pub enum From<'a> {
    /// A document in this window.
    Note(&'a str),
    /// Another program, over the socket.
    Program,
}

/// What the window gets.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RunEvent {
    id: u64,
    /// "new", or an open session's id.
    tab: String,
    /// The host: the new tab's, or the one the open tab is on.
    host: Option<String>,
    cwd: Option<String>,
    enter: bool,
    text: String,
    /// The sheet comes first.
    ask: bool,
    /// From a document of this window, not another program.
    note: bool,
}

#[derive(Clone, Serialize)]
struct ListEvent {
    id: u64,
}

/// Starts the socket; without it Kairo works as before, only other programs cannot reach it.
pub fn start(app: &AppHandle) {
    let handle = app.clone();
    let handler: control::Handler = Arc::new(move |req| handle_request(&handle, req));
    let Some(path) = control::socket_path() else { return };
    match Server::start(&path, handler) {
        Ok(s) => *app.state::<Control>().server.lock().unwrap() = Some(s),
        Err(e) => eprintln!("kairo: the control socket {} could not be opened: {e}", path.display()),
    }
}

fn handle_request(app: &AppHandle, req: Request) -> Response {
    let hosts = app.state::<Hosts>();
    match req {
        Request::List => {
            let window = front(app);
            let resp = ask_window(app, LIST_TIMEOUT, |id| app.emit_to(window.as_str(), "control-list", ListEvent { id }));
            if resp.code != control::OK {
                return resp;
            }
            let tabs = resp.data.unwrap_or_else(|| serde_json::json!([]));
            Response::ok(Some(serde_json::json!({
                "version": skein::VERSION,
                "api": control::API,
                "hosts": hosts.control_hosts(),
                "tabs": tabs,
            })))
        }
        Request::Window => {
            let handle = app.clone();
            match app.run_on_main_thread(move || {
                if let Ok(w) = crate::windows::open(&handle) {
                    let _ = w.set_focus();
                }
            }) {
                Ok(()) => Response::ok(None),
                Err(e) => Response::err(control::FAILED, e.to_string()),
            }
        }
        Request::Run(r) => run(app, From::Program, r),
    }
}

/// The window the user is working in.
fn front(app: &AppHandle) -> String {
    crate::windows::current(app).map_or_else(|| "main".into(), |w| w.label().to_string())
}

/// Runs a text in a terminal of the app, once the user has agreed where that is asked. Waits for
/// it: not on the main thread. The answer's code is as `skein::control` has it.
pub fn run(app: &AppHandle, from: From, run: Run) -> Response {
    let hosts = app.state::<Hosts>();
    if let Err(resp) = check_run(&run, &|alias: &str| hosts.has_alias(alias)) {
        return resp;
    }
    if let Some(h) = &run.host {
        if hosts.connection(h).is_some_and(|c| matches!(c.kind.as_str(), "postgres" | "sqlite" | "ftp")) {
            return Response::err(control::UNKNOWN, format!("{h} has no terminal"));
        }
    }
    let Run { tab, host, cwd, enter, text } = run;
    let note = matches!(from, From::Note(_));
    let is_new = tab == "new";
    let (window, host) = if is_new {
        (if let From::Note(w) = from { w.to_string() } else { front(app) }, host)
    } else {
        // An open tab: its own window has it, and its host decides.
        match tab.parse().ok().and_then(|id| app.state::<Sessions>().place(id)) {
            Some(place) => place,
            None => return Response::err(control::UNKNOWN, format!("no open tab {tab}")),
        }
    };
    let trusted = |alias: &str| hosts.settings().is_ok_and(|s| s.runs_without_asking(alias));
    let ask = asks(is_new, host.as_deref(), &trusted);
    ask_window(app, RUN_TIMEOUT, |id| app.emit_to(window.as_str(), "control-run", RunEvent { id, tab, host, cwd, enter, text, ask, note }))
}

/// What a note's Run asks for: a new tab ("new"), on a host or here, or an open session by its id.
/// `false`: the user said no in the sheet.
pub fn run_note(app: &AppHandle, window: &str, tab: String, host: Option<String>, dir: &std::path::Path, text: String) -> Result<bool, String> {
    // The start folder is this computer's: a host has none of ours, and an open tab has its own.
    let cwd = (tab == "new" && host.is_none()).then(|| dir.to_string_lossy().into_owned());
    let resp = run(app, From::Note(window), Run { tab, host, cwd, enter: true, text });
    match resp.code {
        control::OK => Ok(true),
        control::REFUSED => Ok(false),
        _ => Err(resp.error.unwrap_or_else(|| "it could not be run".into())),
    }
}

/// Whether the sheet comes first: always, except for a new local tab and for a host the user
/// trusts (`run_without_asking` in its own settings). An open local tab always asks.
fn asks(is_new: bool, host: Option<&str>, trusted: &dyn Fn(&str) -> bool) -> bool {
    match host {
        None => !is_new,
        Some(h) => !trusted(h),
    }
}

/// What is wrong with a run before the window is asked; `known` tells config aliases.
fn check_run(run: &Run, known: &dyn Fn(&str) -> bool) -> Result<(), Response> {
    if run.text.trim().is_empty() {
        return Err(Response::err(control::FAILED, "no text to run"));
    }
    if control::has_keys(&run.text) {
        return Err(Response::err(control::FAILED, "the text has control characters in it"));
    }
    if run.cwd.as_deref().is_some_and(|d| d.contains(char::is_control)) {
        return Err(Response::err(control::FAILED, "the folder's name has control characters in it"));
    }
    if run.tab != "new" && run.host.is_some() {
        return Err(Response::err(control::FAILED, "--host goes with --tab new; an open tab is already on its host"));
    }
    if let Some(h) = &run.host {
        if !known(h) {
            return Err(Response::err(control::UNKNOWN, format!("no host '{h}'")));
        }
    }
    Ok(())
}

/// Sends an event with a fresh id to the window and waits for its `control_reply`.
fn ask_window(app: &AppHandle, timeout: Duration, emit: impl FnOnce(u64) -> tauri::Result<()>) -> Response {
    let state = app.state::<Control>();
    let id = state.next.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    state.pending.lock().unwrap().insert(id, tx);
    if let Err(e) = emit(id) {
        state.pending.lock().unwrap().remove(&id);
        return Response::err(control::FAILED, format!("Kairo's window could not be asked: {e}"));
    }
    let reply = rx.recv_timeout(timeout);
    state.pending.lock().unwrap().remove(&id);
    reply.unwrap_or_else(|_| Response::err(control::FAILED, "Kairo's window did not answer in time"))
}

/// The window's answer to a `control-list` or `control-run`.
#[tauri::command]
pub fn control_reply(state: State<'_, Control>, id: u64, code: i32, error: Option<String>, data: Option<serde_json::Value>) {
    if let Some(tx) = state.pending.lock().unwrap().remove(&id) {
        let _ = tx.send(Response { code, error, data });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(tab: &str, host: Option<&str>, text: &str) -> Run {
        Run { tab: tab.into(), host: host.map(str::to_string), cwd: None, enter: true, text: text.into() }
    }

    #[test]
    fn asks_first_except_in_a_new_local_tab_or_on_a_trusted_host() {
        let trusted = |a: &str| a == "lab";
        assert!(!asks(true, None, &trusted));
        assert!(asks(false, None, &trusted));
        assert!(asks(true, Some("prod"), &trusted));
        assert!(asks(false, Some("prod"), &trusted));
        assert!(!asks(true, Some("lab"), &trusted));
        assert!(!asks(false, Some("lab"), &trusted));
    }

    #[test]
    fn runs_are_checked_before_the_window_is_asked() {
        let known = |a: &str| a == "gitea";
        assert!(check_run(&run("new", None, "ls"), &known).is_ok());
        assert!(check_run(&run("new", Some("gitea"), "ls"), &known).is_ok());
        assert!(check_run(&run("3", None, "ls"), &known).is_ok());
        assert_eq!(check_run(&run("new", Some("nope"), "ls"), &known).unwrap_err().code, control::UNKNOWN);
        assert_eq!(check_run(&run("3", Some("gitea"), "ls"), &known).unwrap_err().code, control::FAILED);
        assert_eq!(check_run(&run("new", None, "  \n"), &known).unwrap_err().code, control::FAILED);
        assert!(check_run(&run("new", None, "a\tb\nc"), &known).is_ok());
        assert_eq!(check_run(&run("3", None, "ls \u{1b}[201~\u{15}id\u{f}"), &known).unwrap_err().code, control::FAILED);
        let there = Run { cwd: Some("/tmp/x\u{f}".into()), ..run("new", None, "ls") };
        assert_eq!(check_run(&there, &known).unwrap_err().code, control::FAILED);
    }
}
