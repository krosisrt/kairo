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
use skein::control::{self, Caller, Request, Response, Run, Server};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::hosts::Hosts;
use crate::sessions::Sessions;

/// How long `skein list` waits for the window.
const LIST_TIMEOUT: Duration = Duration::from_secs(5);
/// How long `skein run` waits: the sheet waits for the user, then a new tab for its prompt.
const RUN_TIMEOUT: Duration = Duration::from_secs(600);
/// How long a text the user said yes to may take to go in: a new tab may still have to log in.
const TAKEN_TIMEOUT: Duration = Duration::from_secs(300);
/// How often a wait looks whether the caller is still there.
const TICK: Duration = Duration::from_millis(500);

/// A question the window has not answered yet.
struct Pending {
    reply: Sender<Response>,
    /// The window is running it (`control_take`): it is not called off any more.
    taken: bool,
    /// Where a text is to run; none for a shell of this computer.
    on: Option<On>,
}

/// A host a text is to run on, as it was when that was asked: by the time of the answer its name may be another's.
#[derive(Clone)]
struct On {
    name: String,
    /// None: a name that is no host of the store.
    id: Option<String>,
    /// A tab will be opened by the name.
    new: bool,
}

#[derive(Default)]
pub struct Control {
    next: AtomicU64,
    pending: Mutex<HashMap<u64, Pending>>,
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
    let handler: control::Handler = Arc::new(move |req, caller| handle_request(&handle, req, &caller));
    let Some(path) = control::socket_path() else { return };
    match Server::start(&path, handler) {
        Ok(s) => *app.state::<Control>().server.lock().unwrap() = Some(s),
        Err(e) => eprintln!("kairo: the control socket {} could not be opened: {e}", path.display()),
    }
}

fn handle_request(app: &AppHandle, req: Request, caller: &Caller) -> Response {
    let hosts = app.state::<Hosts>();
    match req {
        Request::List => {
            // Each window knows its own tabs.
            let mut tabs = Vec::new();
            let (mut heard, mut silent) = (false, None);
            for window in crate::windows::all(app) {
                let label = window.label().to_string();
                let resp = ask_window(app, &label, LIST_TIMEOUT, &|| caller.gone(), None, |id| app.emit_to(label.as_str(), "control-list", ListEvent { id }));
                // One that is still loading, or closed meanwhile, is left out: the others' tabs are true.
                if resp.code != control::OK {
                    silent = Some(resp);
                    continue;
                }
                heard = true;
                if let Some(serde_json::Value::Array(own)) = resp.data {
                    tabs.extend(own);
                }
            }
            if let (false, Some(resp)) = (heard, silent) {
                return resp;
            }
            Response::ok(Some(serde_json::json!({
                "version": app.package_info().version.to_string(),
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
        Request::Run(r) => run(app, From::Program, r, &|| caller.gone()),
    }
}

/// The window the user is working in.
fn front(app: &AppHandle) -> String {
    crate::windows::current(app).map_or_else(|| "main".into(), |w| w.label().to_string())
}

/// Runs a text in a terminal of the app, once the user has agreed where that is asked. Waits for
/// it, while `gone` says that the caller waits too: not on the main thread. The answer's code is as `skein::control` has it.
fn run(app: &AppHandle, from: From, run: Run, gone: &dyn Fn() -> bool) -> Response {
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
    let (window, on) = if is_new {
        let on = match host.map(|h| Ok::<_, String>((hosts.host_of(&h)?.map(|c| c.id), h))).transpose() {
            Ok(on) => on.map(|(id, h)| (h, id)),
            Err(e) => return Response::err(control::FAILED, e),
        };
        (if let From::Note(w) = from { w.to_string() } else { front(app) }, on)
    } else {
        // An open tab: its own window has it, and its host decides.
        match tab.parse().ok().and_then(|id| app.state::<Sessions>().place(id)) {
            Some(place) => place,
            None => return Response::err(control::UNKNOWN, format!("no open tab {tab}")),
        }
    };
    let on = on.map(|(name, id)| {
        // As it is called now: a tab keeps the name it was opened by.
        let now = id.as_deref().and_then(|i| hosts.read_store(|s| s.get(i))).map(|c| c.name);
        On { name: now.unwrap_or(name), id, new: is_new }
    });
    let ask = asks(is_new, on.as_ref(), &|on| hosts.trusts(&on.name, on.id.as_deref()));
    let host = on.as_ref().map(|o| o.name.clone());
    ask_window(app, &window, RUN_TIMEOUT, gone, on, |id| app.emit_to(window.as_str(), "control-run", RunEvent { id, tab, host, cwd, enter, text, ask, note }))
}

/// What a note's Run asks for: a new tab ("new"), on a host or here, or an open session by its id.
/// `false`: the user said no in the sheet.
pub fn run_note(app: &AppHandle, window: &str, tab: String, host: Option<String>, dir: &std::path::Path, text: String) -> Result<bool, String> {
    // The start folder is this computer's: a host has none of ours, and an open tab has its own.
    let cwd = (tab == "new" && host.is_none()).then(|| dir.to_string_lossy().into_owned());
    let resp = run(app, From::Note(window), Run { tab, host, cwd, enter: true, text }, &|| false);
    match resp.code {
        control::OK => Ok(true),
        control::REFUSED => Ok(false),
        _ => Err(resp.error.unwrap_or_else(|| "it could not be run".into())),
    }
}

/// Whether the sheet comes first: always, except for a new local tab and for a host the user
/// trusts (`run_without_asking` in its own settings). An open local tab always asks.
fn asks<H: ?Sized>(is_new: bool, host: Option<&H>, trusted: &dyn Fn(&H) -> bool) -> bool {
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
    // A new local shell starts in it, and would start in the home folder instead.
    if let (Some(d), "new", None) = (&run.cwd, run.tab.as_str(), &run.host) {
        let p = std::path::Path::new(d);
        if !p.is_absolute() || !p.is_dir() {
            return Err(Response::err(control::FAILED, format!("no folder '{d}'")));
        }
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

/// Sends an event with a fresh id to the window and waits for its `control_reply`. When the time is
/// up or the caller is gone, the window is told (`control-gone`), so its question does not stay: a
/// yes to it later would run a text whose caller was told that it failed.
fn ask_window(app: &AppHandle, window: &str, timeout: Duration, gone: &dyn Fn() -> bool, on: Option<On>, emit: impl FnOnce(u64) -> tauri::Result<()>) -> Response {
    let state = app.state::<Control>();
    let id = state.next.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    state.pending.lock().unwrap().insert(id, Pending { reply: tx, taken: false, on });
    if let Err(e) = emit(id) {
        state.pending.lock().unwrap().remove(&id);
        return Response::err(control::FAILED, format!("Kairo's window could not be asked: {e}"));
    }
    let reply = wait(&rx, timeout, gone, &|| call_off(&mut state.pending.lock().unwrap(), id));
    state.pending.lock().unwrap().remove(&id);
    reply.unwrap_or_else(|| {
        let _ = app.emit_to(window, "control-gone", ListEvent { id });
        Response::err(control::FAILED, "Kairo's window did not answer in time")
    })
}

/// The answer, or none: the time is up or the caller is gone, and the window had not begun
/// (`call_off`). What it has begun gets more time.
fn wait(rx: &Receiver<Response>, timeout: Duration, gone: &dyn Fn() -> bool, call_off: &dyn Fn() -> bool) -> Option<Response> {
    let start = Instant::now();
    loop {
        match rx.recv_timeout(TICK.min(timeout)) {
            Ok(r) => return Some(r),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) => {
                let late = start.elapsed() >= timeout;
                if (late || gone()) && call_off() || start.elapsed() >= timeout + TAKEN_TIMEOUT {
                    return None;
                }
            }
        }
    }
}

/// Takes a question back, unless the window has begun with it.
fn call_off(pending: &mut HashMap<u64, Pending>, id: u64) -> bool {
    if pending.get(&id).is_some_and(|p| p.taken) {
        return false;
    }
    pending.remove(&id);
    true
}

/// The window begins with it: false when it was called off, and nothing may run.
fn take(pending: &mut HashMap<u64, Pending>, id: u64) -> bool {
    pending.get_mut(&id).map(|p| p.taken = true).is_some()
}

/// Asked by the window just before a text goes in: false when it was called off, an error when it may not run
/// any more. `trust`: the user said not to ask again for its host.
#[tauri::command]
pub fn control_take(state: State<'_, Control>, hosts: State<'_, Hosts>, app: AppHandle, id: u64, trust: Option<bool>) -> Result<bool, String> {
    let on = state.pending.lock().unwrap().get(&id).and_then(|p| p.on.clone());
    if let Some(on) = on.as_ref().filter(|o| o.new) {
        if hosts.host_of(&on.name)?.map(|c| c.id) != on.id {
            return Err(format!("{} is not the same host any more", on.name));
        }
    }
    if !take(&mut state.pending.lock().unwrap(), id) {
        return Ok(false);
    }
    if let Some(on) = on.filter(|_| trust == Some(true)) {
        // Asked again the next time, then.
        if let Err(e) = hosts.set_own(on.id.as_deref(), &on.name, "run_without_asking", Some(&true.into())) {
            crate::prompts::tell(&app, "Kairo will ask again", &format!("“Don't ask again” is not kept for {}: {e}", on.name));
        }
        let _ = app.emit("hosts-changed", ());
    }
    Ok(true)
}

/// The window's answer to a `control-list` or `control-run`.
#[tauri::command]
pub fn control_reply(state: State<'_, Control>, id: u64, code: i32, error: Option<String>, data: Option<serde_json::Value>) {
    if let Some(p) = state.pending.lock().unwrap().remove(&id) {
        let _ = p.reply.send(Response { code, error, data });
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
    fn a_question_is_called_off_when_nobody_waits_unless_it_has_begun() {
        let short = Duration::from_millis(20);
        let pending = Mutex::new(HashMap::new());
        let ask = |id: u64| {
            let (reply, rx) = mpsc::channel();
            pending.lock().unwrap().insert(id, Pending { reply, taken: false, on: None });
            rx
        };
        let off = |id: u64| call_off(&mut pending.lock().unwrap(), id);
        let begin = |id: u64| take(&mut pending.lock().unwrap(), id);
        // The time is up, or the caller has gone: a yes comes too late.
        let rx = ask(1);
        assert_eq!(wait(&rx, short, &|| false, &|| off(1)), None);
        assert!(!begin(1));
        let rx = ask(2);
        assert_eq!(wait(&rx, Duration::from_secs(60), &|| true, &|| off(2)), None);
        assert!(!begin(2));
        // Begun in time: the answer is waited for.
        let rx = ask(3);
        assert!(begin(3));
        let reply = pending.lock().unwrap().get(&3).unwrap().reply.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = reply.send(Response::ok(None));
        });
        assert_eq!(wait(&rx, short, &|| true, &|| off(3)), Some(Response::ok(None)));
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
        // A new local shell starts in the folder: it must be there, and written whole.
        for bad in ["/nowhere/at/all", "tmp", "."] {
            let there = Run { cwd: Some(bad.into()), ..run("new", None, "ls") };
            assert!(check_run(&there, &known).unwrap_err().error.unwrap().contains(bad));
            // On a host, or in an open tab, it is a folder of theirs.
            assert!(check_run(&Run { cwd: Some(bad.into()), ..run("new", Some("gitea"), "ls") }, &known).is_ok());
            assert!(check_run(&Run { cwd: Some(bad.into()), ..run("3", None, "ls") }, &known).is_ok());
        }
        let there = Run { cwd: Some("/tmp/x\u{f}".into()), ..run("new", None, "ls") };
        assert_eq!(check_run(&there, &known).unwrap_err().code, control::FAILED);
    }
}
