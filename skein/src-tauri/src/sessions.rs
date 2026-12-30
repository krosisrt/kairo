//! The session registry and its commands (DESIGN §3). Output reaches the UI through one raw
//! `ipc::Channel` per session (an `ArrayBuffer` in JS); the end comes through a second, JSON
//! channel. The log is written by the core before the UI sees a byte.

use serde::{Deserialize, Serialize};
use skein::logging::debug::{self, DebugFile};
use skein::logging::{LogConfig, LogMeta, SessionLog};
use crate::hosts::Hosts;
use crate::prompts::Prompts;
use skein::secrets::{Keychain, Store};
use skein::pty::{Event, Exit, Session, Size, Spec, Target};
use skein::sshconfig::effective;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};

/// Where a session's output and events go: the channels of the window showing it. While the
/// session moves to another window (SKEIN-19, Move to New Window or a dragged tab) they are held
/// here, then sent on to that window's channels. The held output stays small: with nothing
/// acknowledged, flow control stops the reader (skein::pty).
struct Sink {
    /// The label of that window: the session ends with it.
    window: String,
    output: Channel<InvokeResponseBody>,
    events: Channel<SessionEvent>,
    /// Bytes sent to that window.
    sent: u64,
    /// The end of them, to find an escape sequence that a hold cuts in two.
    tail: Vec<u8>,
    held: Option<Held>,
}

#[derive(Default)]
struct Held {
    /// The beginning of a sequence the old window has and has not drawn: the next one needs it whole.
    cut: Vec<u8>,
    bytes: Vec<u8>,
    events: Vec<SessionEvent>,
}

const TAIL: usize = 4096;

impl Sink {
    fn new(window: &str, output: Channel<InvokeResponseBody>, events: Channel<SessionEvent>) -> Self {
        Sink { window: window.into(), output, events, sent: 0, tail: Vec::new(), held: None }
    }

    fn output(&mut self, bytes: Vec<u8>) {
        self.sent += bytes.len() as u64;
        self.tail.extend_from_slice(&bytes[bytes.len().saturating_sub(TAIL)..]);
        self.tail.drain(..self.tail.len().saturating_sub(TAIL));
        let _ = self.output.send(InvokeResponseBody::Raw(bytes));
    }

    /// From now on output waits. Gives how many bytes the window was sent: it copies the screen
    /// once it has drawn them all.
    fn hold(&mut self) -> u64 {
        if self.held.is_none() {
            let cut = self.tail[self.tail.len() - unfinished(&self.tail)..].to_vec();
            self.held = Some(Held { cut, ..Held::default() });
        }
        self.sent
    }

    /// Another window takes the session over, with what was held. Not if it was called off meanwhile.
    fn attach(&mut self, window: &str, output: Channel<InvokeResponseBody>, events: Channel<SessionEvent>) -> Result<(), String> {
        let Some(mut held) = self.held.take() else { return Err("the session stayed in its window".into()) };
        *self = Sink::new(window, output, events);
        held.cut.append(&mut held.bytes);
        self.send_held(held.cut, held.events);
        Ok(())
    }

    /// The move was called off: the window gets it all back.
    fn release(&mut self) -> bool {
        let Some(held) = self.held.take() else { return false };
        self.send_held(held.bytes, held.events);
        true
    }

    fn send_held(&mut self, bytes: Vec<u8>, events: Vec<SessionEvent>) {
        if !bytes.is_empty() {
            self.output(bytes);
        }
        for e in events {
            let _ = self.events.send(e);
        }
    }

    fn send(&mut self, ev: Event) {
        let event = match ev {
            Event::Output(bytes) => {
                match &mut self.held {
                    Some(held) => held.bytes.extend_from_slice(&bytes),
                    None => self.output(bytes),
                }
                return;
            }
            Event::LogPart(p) => SessionEvent::Log { path: p.display().to_string() },
            Event::LogFailed(message) => SessionEvent::LogError { message },
            Event::Exit(x) => SessionEvent::Exit(x),
        };
        match &mut self.held {
            Some(held) => held.events.push(event),
            None => {
                let _ = self.events.send(event);
            }
        }
    }
}

/// How many bytes at the end of `b` belong to an escape sequence or a character that goes on.
fn unfinished(b: &[u8]) -> usize {
    if let Some(at) = b.iter().rposition(|c| *c == 0x1b) {
        let seq = &b[at + 1..];
        let done = match seq.first() {
            None => false,
            Some(b'[') => seq[1..].iter().any(|c| (0x40..=0x7e).contains(c)),
            // Strings: they end with BEL, or with ESC \, whose ESC is then the last one.
            Some(b']' | b'P' | b'X' | b'^' | b'_') => seq.contains(&0x07),
            Some(0x20..=0x2f) => seq[1..].iter().any(|c| (0x30..=0x7e).contains(c)),
            Some(_) => true,
        };
        if !done {
            return b.len() - at;
        }
    }
    let Some(at) = b.iter().rposition(|c| c & 0xc0 != 0x80) else { return 0 };
    let need = match b[at] {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => 1,
    };
    let have = b.len() - at;
    if have < need { have } else { 0 }
}

/// A macro's secret that the keychain took longer for is not typed: a login question gives up after a minute or two,
/// and the shell behind it would get the secret.
const SECRET_WAIT: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Sessions {
    next: AtomicU32,
    /// Sessions on their way (`session_open` runs beside the main thread), with their window: one whose
    /// window closes meanwhile is no longer here.
    opening: Mutex<HashMap<u32, String>>,
    /// Read by a session from the making of its log until it is in the maps. Who has the other side sees
    /// every log that is being written: quit, and deleting a log.
    starting: RwLock<()>,
    /// The app is quitting: nothing starts any more.
    quitting: AtomicBool,
    /// Secrets on their way from the keychain that are no longer wanted, by their ticket.
    called_off: Mutex<HashSet<u64>>,
    map: Mutex<HashMap<u32, Arc<Session>>>,
    /// Each session's channels (SKEIN-19: a session can move to another window).
    sinks: Mutex<HashMap<u32, Arc<Mutex<Sink>>>>,
    /// The askpass environment of sessions that use skein's prompts, to forget their token.
    askpass_env: Mutex<HashMap<u32, Vec<(String, String)>>>,
    /// Debug connections' files (SKEIN-17), read by the panel under the terminal.
    debug: Mutex<HashMap<u32, DebugFile>>,
    /// Each ssh session's row in the store's history (SKEIN-40), closed with it.
    history: Mutex<HashMap<u32, i64>>,
    /// The host each ssh session was opened on, and its id then (none: an address that was typed): who types
    /// into it from outside is asked by it (control.rs).
    targets: Mutex<HashMap<u32, (String, Option<String>)>>,
    /// None when no data folder could be found: sessions then run unlogged and say so.
    pub log_cfg: Option<LogConfig>,
}

impl Sessions {
    pub fn new(log_cfg: Option<LogConfig>) -> Self {
        Self {
            next: AtomicU32::new(1),
            opening: Mutex::default(),
            starting: RwLock::default(),
            quitting: AtomicBool::new(false),
            called_off: Mutex::default(),
            map: Mutex::default(),
            sinks: Mutex::default(),
            askpass_env: Mutex::default(),
            debug: Mutex::default(),
            history: Mutex::default(),
            targets: Mutex::default(),
            log_cfg,
        }
    }

    pub fn get(&self, id: u32) -> Result<Arc<Session>, String> {
        self.map.lock().unwrap().get(&id).cloned().ok_or_else(|| format!("no session {id}"))
    }

    /// An open session's window, and its host with its id (none: a shell of this computer).
    pub fn place(&self, id: u32) -> Option<(String, Option<(String, Option<String>)>)> {
        let window = self.sinks.lock().unwrap().get(&id)?.lock().unwrap().window.clone();
        Some((window, self.targets.lock().unwrap().get(&id).cloned()))
    }

    fn begin(&self, window: &str) -> u32 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.opening.lock().unwrap().insert(id, window.into());
        id
    }

    /// The session is in the maps, or failed. False: its window closed meanwhile. Asked after it is
    /// in the maps, and the window's end looks there after this: one of the two ends it.
    fn arrived(&self, id: u32) -> bool {
        self.opening.lock().unwrap().remove(&id).is_some()
    }

    /// Before a session makes its log and runs; held until it is in the maps.
    fn start(&self) -> Result<RwLockReadGuard<'_, ()>, String> {
        let starting = self.starting.read().unwrap_or_else(|p| p.into_inner());
        if self.quitting.load(Ordering::SeqCst) {
            return Err("Kairo is quitting".into());
        }
        Ok(starting)
    }

    /// No session is between its log and the maps while this is held.
    pub fn settled(&self) -> RwLockWriteGuard<'_, ()> {
        self.starting.write().unwrap_or_else(|p| p.into_inner())
    }

    /// Sends a secret that came from the keychain, unless it was called off or its session ended
    /// meanwhile: the keychain may have waited for the user for minutes.
    fn hand_over(&self, id: u32, ticket: u64, secret: &str, waited: Duration) -> Result<(), String> {
        let mut off = self.called_off.lock().unwrap();
        if off.remove(&ticket) {
            return Err("the secret was not sent".into());
        }
        if waited > SECRET_WAIT {
            return Err(format!("the secret was not sent: the keychain took {} seconds to answer, and the question it was for may be gone. Try again", waited.as_secs()));
        }
        self.get(id)?.write(secret.as_bytes()).map_err(|e| e.to_string())
    }

    /// The app is quitting: end every session and finish its log now. One still reading its host's
    /// config starts nothing any more; one that has made its log is waited for, a moment.
    pub fn shutdown_all(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        let _settled = self.settled();
        self.opening.lock().unwrap().clear();
        let sessions: Vec<_> = self.map.lock().unwrap().drain().map(|(_, s)| s).collect();
        for s in sessions {
            s.shutdown();
        }
    }

    /// The log files of sessions still open (kept by retention).
    pub fn open_log_files(&self) -> Vec<std::path::PathBuf> {
        let map = self.map.lock().unwrap();
        let mut files: Vec<_> = map.values().filter_map(|s| s.log_paths()).flat_map(|(t, c)| [t, c]).collect();
        files.extend(self.debug.lock().unwrap().values().map(|d| d.path().to_path_buf()));
        files
    }
}

/// What to open: a local shell, or ssh to what was typed (an alias or `user@host:port`).
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum OpenRequest {
    /// `cwd`: where the shell starts (`skein run --cwd`, SKEIN-2); home when unset or not a folder.
    /// `profile`: a local shell profile or a command of the store (SKEIN-46), by name.
    Local {
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default)]
        profile: Option<String>,
    },
    /// `debug`: 1 to 3 connects in debug mode (SKEIN-17: ssh's `-v`…, a connection of its
    /// own, the output in its own file); 0 or absent, a plain connection.
    Ssh {
        target: String,
        #[serde(default)]
        debug: u8,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    id: u32,
    /// The tab's label.
    title: String,
    /// The text log, or None when unlogged.
    log_path: Option<String>,
    /// Why there is no log, when there isn't one.
    log_error: Option<String>,
    /// The remote user (`ssh -G`), or the local one: a macro's `{{user}}`.
    user: String,
    /// A debug connection's file (SKEIN-17), read with `debug_read`.
    debug_path: Option<String>,
    /// The jump hosts on the way, you first (SKEIN-26); empty for a direct host or a local shell.
    route: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SessionEvent {
    Exit(Exit),
    /// The log moved on to a new part (size limit): the status bar shows this path now.
    Log { path: String },
    /// The log could not be written: the tab shows it is no longer logged.
    LogError { message: String },
}

/// Off the main thread: `ssh -G` runs what a `Match exec` of the config says and may ask the DNS, for
/// the host and for each jump host, and every window would wait for it.
// A Tauri command's arguments are the IPC call's fields; a struct would only rename them.
#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn session_open(
    window: tauri::WebviewWindow,
    state: State<'_, Sessions>,
    hosts: State<'_, Hosts>,
    prompts: State<'_, Prompts>,
    request: OpenRequest,
    tab: String,
    cols: u16,
    rows: u16,
    output: Channel<InvokeResponseBody>,
    events: Channel<SessionEvent>,
) -> Result<SessionInfo, String> {
    let id = state.begin(window.label());
    let opened = open(id, &window, &state, &hosts, &prompts, request, tab, Size { cols, rows }, output, events);
    if opened.is_err() {
        forget(&state, &prompts, &hosts, id); // its login's token
    }
    if !state.arrived(id) {
        if let Some(s) = state.map.lock().unwrap().remove(&id) {
            s.end("window closed");
        }
        forget(&state, &prompts, &hosts, id);
        return Err("its window has closed".into());
    }
    opened
}

#[allow(clippy::too_many_arguments)]
fn open(
    id: u32,
    window: &tauri::WebviewWindow,
    state: &Sessions,
    hosts: &Hosts,
    prompts: &Prompts,
    request: OpenRequest,
    tab: String,
    size: Size,
    output: Channel<InvokeResponseBody>,
    events: Channel<SessionEvent>,
) -> Result<SessionInfo, String> {
    let Size { cols, rows } = size;
    // Per-host settings (DESIGN §6): logging on or off, extra -o options.
    let settings = hosts.settings().unwrap_or_default();
    let mut askpass_env = Vec::new();
    let mut debug_level = 0u8;
    let mut route: Vec<String> = Vec::new();
    let host_id = match &request {
        OpenRequest::Ssh { target, .. } => hosts.connection(target).map(|c| c.id),
        OpenRequest::Local { .. } => None,
    };
    let (mut spec, host, title, user_host) = match &request {
        // A local shell profile or a command (SKEIN-46): as its fields say, logged under its name.
        OpenRequest::Local { profile: Some(name), .. } if !name.is_empty() => {
            let (spec, c) = hosts.spec_for(name)?;
            let title = c.title.clone().unwrap_or_else(|| c.name.clone());
            (spec, c.name, title, None)
        }
        // A mosh host (SKEIN-46): mosh with its fields through --ssh; ssh -G with the same says
        // who and where, as for ssh.
        OpenRequest::Ssh { target, .. } if is_mosh(hosts, target) => {
            let t = Target::parse(target)?;
            let (spec, _) = hosts.spec_for(&t.host)?;
            let resolved_g = effective::resolve_with(&t.host, &hosts.run_options(&t.host)).ok();
            let user_host = resolved_g.as_ref().and_then(|e| e.user_host());
            route = resolved_g.map(|e| effective::chain_from(&e, &effective::resolve).labels()).unwrap_or_default();
            (spec, t.host.clone(), t.label(), user_host)
        }
        OpenRequest::Local { cwd, .. } => {
            let mut spec = Spec::local_shell();
            if let Some(dir) = cwd.as_deref().map(std::path::PathBuf::from).filter(|d| d.is_dir()) {
                spec.cwd = Some(dir);
            }
            (spec, "local".to_string(), shell_name(), None)
        }
        OpenRequest::Ssh { target, debug } => {
            let t = Target::parse(target)?;
            debug_level = (*debug).min(3);
            let resolved = hosts.resolve(&settings, &t.host);
            // A host Skein runs itself (SKEIN-40, skein::connect): its fields first, so they win.
            let own = hosts.run_options(target);
            let mut options: Vec<(String, String)> = own.clone();
            let extra: Vec<(String, String)> = resolved
                .iter()
                .find(|r| r.key == "ssh_options")
                .and_then(|r| r.value.as_object())
                .map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
                .unwrap_or_default();
            options.extend(extra);
            // Keep-alive (DESIGN §6), unless the host's own ssh options set it.
            if let Some(n) = resolved.iter().find(|r| r.key == "keepalive").and_then(|r| r.value.as_u64()) {
                if n > 0 && !options.iter().any(|(k, _)| k.eq_ignore_ascii_case("ServerAliveInterval")) {
                    options.push(("ServerAliveInterval".into(), n.to_string()));
                }
            }
            // Debug mode opens a connection of its own (debug::ssh_args); the first -o given wins
            // in ssh, so the host's own sharing options must not come before it.
            if debug_level > 0 {
                options.retain(|(k, _)| !k.eq_ignore_ascii_case("ControlMaster") && !k.eq_ignore_ascii_case("ControlPath"));
            }
            // user@hostname for the log header; a failure here is not a reason not to connect.
            let resolved_g = effective::resolve_with(target, &own).ok();
            let user_host = resolved_g.as_ref().and_then(|e| e.user_host());
            // The way there (SKEIN-26): the tab's tooltip and the status bar show it.
            route = resolved_g.map(|e| effective::chain_from(&e, &effective::resolve).labels()).unwrap_or_default();
            let mut spec = Spec::ssh_with(&t, &options)?;
            // Login prompts in skein's dialog, or answered from the keychain (DESIGN §8).
            let value = |k: &str| resolved.iter().find(|r| r.key == k).and_then(|r| r.value.as_str().map(str::to_string));
            let secret = value("login_secret").filter(|s| !s.is_empty());
            if secret.is_some() || value("prompts").as_deref() == Some("dialog") {
                // Without the socket the prompts stay in the terminal, as plain ssh.
                match prompts.env_for(hosts, &t.host, crate::prompts::To { target: target.clone(), options: options.clone() }, secret, window.label()) {
                    Ok(env) => {
                        state.askpass_env.lock().unwrap().insert(id, env.clone());
                        askpass_env = env;
                        spec.env.extend(askpass_env.iter().cloned());
                    }
                    Err(e) => eprintln!("skein: prompts stay in the terminal: {e}"),
                }
            }
            (spec, t.host.clone(), t.label(), user_host)
        }
    };
    let log_on = hosts
        .resolve(&settings, &host)
        .iter()
        .find(|r| r.key == "log")
        .and_then(|r| r.value.as_bool())
        .unwrap_or(true);
    let tab = if tab.trim().is_empty() { title.clone() } else { tab };
    let user = match &user_host {
        Some(uh) => uh.split('@').next().unwrap_or_default().to_string(),
        None => std::env::var("USER").unwrap_or_default(),
    };
    let (debug_host, debug_tab) = (host.clone(), tab.clone());
    // For the debug file; before the log is made, since it can take as long as the config likes.
    let config_said = match &request {
        OpenRequest::Ssh { target, .. } if debug_level > 0 => Some(effective::raw_with(target, &hosts.run_options(target))),
        _ => None,
    };

    let _starting = state.start()?;
    let (log, log_error) = match &state.log_cfg {
        _ if !log_on => (None, Some("logging is off for this host (settings)".to_string())),
        Some(cfg) => {
            let meta = LogMeta { host, tab, user_host, cols, rows };
            match SessionLog::create(cfg.clone(), meta) {
                Ok(l) => (Some(l), None),
                Err(e) => (None, Some(format!("could not create the log: {e}"))),
            }
        }
        None => (None, Some("no data folder for logs".to_string())),
    };

    // Debug mode (SKEIN-17): the file beside the session's logs, Skein's own lines first, then
    // ssh's (-E), and how it ended.
    let debug_file = match (&request, debug_level) {
        (OpenRequest::Ssh { target, .. }, 1..) => {
            let root = state.log_cfg.as_ref().map(|c| c.root.clone()).ok_or("debug mode needs the logs folder, and there is none")?;
            let path = debug::path_for(&root, &debug_host, &debug_tab, log.as_ref().map(|l| l.paths().0));
            let file = DebugFile::create(path).map_err(|e| format!("could not create the debug file: {e}"))?;
            spec.insert_before_destination(debug::ssh_args(debug_level, file.path()));
            let _ = file.note(&debug::header(&window.app_handle().package_info().version.to_string(), target, debug_level));
            let _ = file.note(&match config_said {
                Some(Ok(g)) => g.lines().map(|l| format!("ssh -G: {l}")).collect::<Vec<_>>().join("\n"),
                Some(Err(e)) => format!("ssh -G failed: {e}"),
                None => String::new(),
            });
            let _ = file.note(&format!("command: {}", debug::command_line(&spec.program, &spec.args)));
            if !askpass_env.is_empty() {
                prompts.note_to(&askpass_env, file.clone());
            }
            Some(file)
        }
        _ => None,
    };

    let sink = Arc::new(Mutex::new(Sink::new(window.label(), output, events)));
    let to = sink.clone();
    let noted = debug_file.clone();
    let session = Session::spawn(&spec, size, log, move |ev| {
        if let (Some(d), Event::Exit(x)) = (&noted, &ev) {
            let _ = d.note(&debug::exit_note(x.code, x.signal.as_deref()));
        }
        to.lock().unwrap().send(ev)
    })
    .map_err(|e| format!("could not start {}: {e}", spec.program))?;

    let log_path = session.log_paths().map(|(t, _)| t.display().to_string());
    // History (D7: which host, when; never output or keystrokes): Quick connect's recents.
    let opened = match &request {
        OpenRequest::Ssh { target, .. } => Some(target.as_str()),
        OpenRequest::Local { profile: Some(p), .. } if !p.is_empty() => Some(p.as_str()),
        OpenRequest::Local { .. } => None,
    };
    if let Some(row) = opened.and_then(|t| hosts.record_open(t)) {
        state.history.lock().unwrap().insert(id, row);
    }
    if let OpenRequest::Ssh { target, .. } = &request {
        state.targets.lock().unwrap().insert(id, (target.clone(), host_id));
    }
    state.map.lock().unwrap().insert(id, Arc::new(session));
    state.sinks.lock().unwrap().insert(id, sink);
    let debug_path = debug_file.as_ref().map(|d| d.path().display().to_string());
    if let Some(d) = debug_file {
        state.debug.lock().unwrap().insert(id, d);
    }
    Ok(SessionInfo { id, title, log_path, log_error, user, debug_path, route })
}

/// Input from the terminal: keystrokes, paste. Never logged (D7).
#[tauri::command]
pub fn session_write(state: State<'_, Sessions>, id: u32, data: String) -> Result<(), String> {
    state.get(id)?.write(data.as_bytes()).map_err(|e| e.to_string())
}

/// Output processed by xterm.js (flow control: skein::pty module docs).
#[tauri::command]
pub fn session_ack(state: State<'_, Sessions>, id: u32, bytes: u64) {
    if let Ok(s) = state.get(id) {
        s.ack(bytes);
    }
}

#[tauri::command]
pub fn session_resize(state: State<'_, Sessions>, id: u32, cols: u16, rows: u16) -> Result<(), String> {
    state.get(id)?.resize(Size { cols, rows }).map_err(|e| e.to_string())
}

/// Closes a tab's session: ends the program if it still runs, and forgets it.
#[tauri::command]
pub fn session_close(state: State<'_, Sessions>, prompts: State<'_, Prompts>, hosts: State<'_, Hosts>, id: u32) {
    if let Some(s) = state.map.lock().unwrap().remove(&id) {
        s.kill();
    }
    forget(&state, &prompts, &hosts, id);
}

fn forget(state: &Sessions, prompts: &Prompts, hosts: &Hosts, id: u32) {
    if let Some(row) = state.history.lock().unwrap().remove(&id) {
        hosts.record_close(row);
    }
    state.sinks.lock().unwrap().remove(&id);
    state.targets.lock().unwrap().remove(&id);
    state.debug.lock().unwrap().remove(&id);
    if let Some(env) = state.askpass_env.lock().unwrap().remove(&id) {
        prompts.forget(&env);
    }
}

/// A window closed: its sessions end. One on its way to another window goes on there.
pub fn close_window(app: &AppHandle, label: &str) {
    let state = app.state::<Sessions>();
    state.opening.lock().unwrap().retain(|_, w| w != label);
    let sinks: Vec<_> = state.sinks.lock().unwrap().iter().map(|(id, s)| (*id, s.clone())).collect();
    for (id, s) in sinks {
        let its = {
            let s = s.lock().unwrap();
            s.window == label && s.held.is_none()
        };
        if its {
            // The log finished here: with the last window the app ends too.
            if let Some(s) = state.map.lock().unwrap().remove(&id) {
                s.end("window closed");
            }
            forget(&state, &app.state::<Prompts>(), &app.state::<Hosts>(), id);
        }
    }
}

fn sink(state: &Sessions, id: u32) -> Result<Arc<Mutex<Sink>>, String> {
    state.sinks.lock().unwrap().get(&id).cloned().ok_or_else(|| format!("no session {id}"))
}

/// A session is moving to another window (SKEIN-19): its output waits until that window
/// attaches (or the move is called off). Gives how many bytes this window was sent: it copies its
/// screen only once it has drawn them all, or what comes between is lost (docs/one-app/PLAN.md §2.1).
#[tauri::command]
pub fn session_hold(state: State<'_, Sessions>, id: u32) -> Result<u64, String> {
    Ok(sink(&state, id)?.lock().unwrap().hold())
}

/// A window takes a session over: its channels from now on, after what was held meanwhile.
#[tauri::command]
pub fn session_attach(
    window: tauri::WebviewWindow,
    state: State<'_, Sessions>,
    id: u32,
    output: Channel<InvokeResponseBody>,
    events: Channel<SessionEvent>,
) -> Result<(), String> {
    sink(&state, id)?.lock().unwrap().attach(window.label(), output, events)
}

/// The move is called off (the new window never attached): the old window gets it all back. False
/// when the other window had taken it already.
#[tauri::command]
pub fn session_release(state: State<'_, Sessions>, id: u32) -> Result<bool, String> {
    Ok(sink(&state, id)?.lock().unwrap().release())
}

/// A macro's `{{secret:name}}` (DESIGN §8): from the keychain straight to the session; the UI
/// never sees it, and logs hold output only. The keychain may ask the user first: until it answers,
/// the page sends the session nothing else, and `session_secret_stop` with the same `ticket` calls it off.
#[tauri::command(async)]
pub fn session_send_secret(state: State<'_, Sessions>, id: u32, name: String, ticket: u64) -> Result<(), String> {
    state.get(id)?;
    let asked = std::time::Instant::now();
    let value = Keychain.get(&name)?.ok_or_else(|| format!("no secret named {name:?} in the keychain"))?;
    state.hand_over(id, ticket, &value, asked.elapsed())
}

/// The macro was stopped: a secret still on its way is not sent.
#[tauri::command]
pub fn session_secret_stop(state: State<'_, Sessions>, ticket: u64) {
    state.called_off.lock().unwrap().insert(ticket);
}

/// New lines of a debug connection's file (SKEIN-17), from byte `from`; the panel asks again
/// with `next`. From 0, a long file gives its end. By path, not by session: the panel reads
/// the last lines after the session has closed, and across a reconnect (a new file). Only a
/// debug file inside the logs folder is read.
#[derive(Serialize)]
pub struct DebugRead {
    lines: Vec<String>,
    next: u64,
}

#[tauri::command]
pub fn debug_read(state: State<'_, Sessions>, path: String, from: u64) -> Result<DebugRead, String> {
    let root = state.log_cfg.as_ref().ok_or("no logs folder")?.root.canonicalize().map_err(|e| e.to_string())?;
    let file = std::path::Path::new(&path).canonicalize().map_err(|e| e.to_string())?;
    if !file.starts_with(&root) || !file.to_string_lossy().ends_with(debug::SUFFIX) {
        return Err("not a debug file of Kairo's".into());
    }
    let (lines, next) = debug::read_lines(&file, from).map_err(|e| e.to_string())?;
    Ok(DebugRead { lines, next })
}

/// The folder holding the logs, for the status bar.
#[tauri::command]
pub fn log_root(state: State<'_, Sessions>) -> Option<String> {
    state.log_cfg.as_ref().map(|c| c.root.display().to_string())
}

/// Whether `target` names a mosh host of the store (SKEIN-46).
fn is_mosh(hosts: &Hosts, target: &str) -> bool {
    Target::parse(target).ok().and_then(|t| hosts.connection(&t.host)).is_some_and(|c| c.kind == "mosh")
}

fn shell_name() -> String {
    std::env::var("SHELL")
        .ok()
        .and_then(|s| s.rsplit('/').next().map(str::to_string))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "sh".into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn collect() -> (Channel<InvokeResponseBody>, Arc<Mutex<Vec<u8>>>) {
        let got = Arc::new(Mutex::new(Vec::new()));
        let g = got.clone();
        let ch = Channel::new(move |body| {
            if let InvokeResponseBody::Raw(bytes) = body {
                g.lock().unwrap().extend(bytes);
            }
            Ok(())
        });
        (ch, got)
    }

    fn sink_to(window: &str) -> (Sink, Arc<Mutex<Vec<u8>>>) {
        let (output, got) = collect();
        (Sink::new(window, output, Channel::new(|_| Ok(()))), got)
    }

    /// A program that writes what it is given into a file, once it reads.
    #[cfg(unix)]
    pub(crate) fn reader(into: &std::path::Path, log: Option<SessionLog>) -> Session {
        let script = format!("stty raw -echo; printf ready; exec cat > '{}'", into.display());
        let spec = Spec { program: "/bin/sh".into(), args: vec!["-c".into(), script], env: Vec::new(), cwd: None };
        let (tx, rx) = std::sync::mpsc::channel();
        let s = Session::spawn(&spec, Size { cols: 80, rows: 24 }, log, move |e| {
            if let Event::Output(b) = e {
                let _ = tx.send(b);
            }
        })
        .unwrap();
        let mut out = Vec::new();
        while !out.ends_with(b"ready") {
            out.extend(rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap());
        }
        s
    }

    #[cfg(unix)]
    #[test]
    fn a_secret_called_off_or_too_late_is_not_sent() {
        let dir = tempfile::tempdir().unwrap();
        let got = dir.path().join("got");
        let s = Sessions::new(None);
        s.map.lock().unwrap().insert(1, Arc::new(reader(&got, None)));
        s.called_off.lock().unwrap().insert(7); // as session_secret_stop, while the keychain asked
        assert!(s.hand_over(1, 7, "made-up-1", Duration::ZERO).unwrap_err().contains("not sent"));
        // The login question timed out meanwhile: the shell behind it would get the secret.
        assert!(s.hand_over(1, 8, "made-up-4", Duration::from_secs(90)).unwrap_err().contains("took 90 seconds"));
        s.hand_over(1, 8, "made-up-2", Duration::from_secs(20)).unwrap();
        for _ in 0..500 {
            if std::fs::read_to_string(&got).is_ok_and(|t| !t.is_empty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(std::fs::read_to_string(&got).unwrap(), "made-up-2");
        let gone = s.map.lock().unwrap().remove(&1).unwrap(); // its tab closed
        assert!(s.hand_over(1, 9, "made-up-3", Duration::ZERO).is_err());
        drop(gone);
    }

    /// A session that takes a while between its log, which it says it has `made`, and the maps.
    #[cfg(unix)]
    pub(crate) fn start_slowly(s: &Sessions, got: &std::path::Path, made: std::sync::mpsc::Sender<std::path::PathBuf>) {
        let id = s.begin("main");
        let _starting = s.start().unwrap();
        let meta = LogMeta { host: "h".into(), tab: "h".into(), user_host: None, cols: 80, rows: 24 };
        let log = SessionLog::create(s.log_cfg.clone().unwrap(), meta).unwrap();
        made.send(log.paths().0.to_path_buf()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        s.map.lock().unwrap().insert(id, Arc::new(reader(got, Some(log))));
    }

    /// Quit while a session is between its log and the maps: it is waited for, and its log is finished.
    #[cfg(unix)]
    #[test]
    fn quit_ends_a_session_that_is_just_starting() {
        let dir = tempfile::tempdir().unwrap();
        let s = Sessions::new(Some(LogConfig::with_root(dir.path().join("logs"))));
        let (made, is_made) = std::sync::mpsc::channel();
        std::thread::scope(|t| {
            t.spawn(|| start_slowly(&s, &dir.path().join("got"), made));
            let text = is_made.recv().unwrap();
            s.shutdown_all();
            assert!(s.map.lock().unwrap().is_empty());
            assert!(std::fs::read_to_string(&text).unwrap().contains("session ended (app quit)"));
        });
        assert!(s.start().is_err(), "and nothing starts after it");
    }

    #[test]
    fn a_session_whose_window_closes_while_it_opens_does_not_arrive() {
        let s = Sessions::new(None);
        let (gone, stays) = (s.begin("main-2"), s.begin("main"));
        s.opening.lock().unwrap().retain(|_, w| w != "main-2"); // as close_window
        assert!(!s.arrived(gone));
        assert!(s.arrived(stays));
        s.begin("main");
        s.shutdown_all();
        assert!(s.opening.lock().unwrap().is_empty());
    }

    /// SKEIN-19: a session moving to another window loses nothing and sends nothing twice.
    #[test]
    fn a_held_session_sends_what_it_held_to_the_window_that_takes_it() {
        let (mut sink, old) = sink_to("main");
        sink.send(Event::Output(b"before ".to_vec()));
        assert_eq!(sink.hold(), 7);
        sink.send(Event::Output(b"while ".to_vec()));
        assert_eq!(sink.hold(), 7);
        let (new, new_got) = collect();
        sink.attach("main-2", new, Channel::new(|_| Ok(()))).unwrap();
        sink.send(Event::Output(b"after".to_vec()));
        assert_eq!(&*old.lock().unwrap(), b"before ");
        assert_eq!(&*new_got.lock().unwrap(), b"while after");
        // What the new window was sent counts from its own beginning.
        assert_eq!(sink.window, "main-2");
        assert_eq!(sink.hold(), 11);
    }

    #[test]
    fn a_move_called_off_gives_the_old_window_everything_back() {
        let (mut sink, old) = sink_to("main");
        sink.send(Event::Output(b"\x1b[3".to_vec()));
        sink.hold();
        sink.send(Event::Output(b"1mkept".to_vec()));
        assert!(sink.release());
        // The old window has the beginning already.
        assert_eq!(&*old.lock().unwrap(), b"\x1b[31mkept");
        // Too late for the window that was to take it.
        assert!(sink.attach("main-2", collect().0, Channel::new(|_| Ok(()))).is_err());
        assert_eq!(sink.window, "main");
        assert!(!sink.release());
    }

    #[test]
    fn a_sequence_cut_by_the_move_reaches_the_new_window_whole() {
        let (mut sink, _) = sink_to("main");
        sink.send(Event::Output(b"text \x1b[3".to_vec()));
        sink.hold();
        sink.send(Event::Output(b"1mred".to_vec()));
        let (new, got) = collect();
        sink.attach("main-2", new, Channel::new(|_| Ok(()))).unwrap();
        assert_eq!(&*got.lock().unwrap(), b"\x1b[31mred");
    }

    #[test]
    fn what_goes_on_after_the_last_byte() {
        for whole in ["", "a", "\x1b[31m", "\x1b[31mtext", "\x1b]0;title\x07", "\x1b]0;title\x1b\\", "\x1b(B", "\x1b7", "é", "日本"] {
            assert_eq!(unfinished(whole.as_bytes()), 0, "{whole:?}");
        }
        for (cut, n) in [("ab\x1b", 1), ("ab\x1b[", 2), ("\x1b[31;1", 6), ("x\x1b]0;tit", 7), ("\x1b(", 2)] {
            assert_eq!(unfinished(cut.as_bytes()), n, "{cut:?}");
        }
        assert_eq!(unfinished(&"é".as_bytes()[..1]), 1);
        assert_eq!(unfinished(&"日".as_bytes()[..2]), 2);
    }
}
