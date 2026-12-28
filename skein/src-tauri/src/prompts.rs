//! Login prompts and stored secrets (DESIGN §8): the askpass server, the dialog's round trip,
//! and the keychain commands. See `skein::askpass` for the helper and the socket.
//!
//! An ssh session gets askpass only when its host has a `login_secret` or `prompts = "dialog"`;
//! otherwise prompts stay in the terminal, as plain ssh shows them.
//!
//! Answers:
//! - a password or passphrase prompt of the host itself, when it has a stored secret: from the
//!   keychain, once per connection (a second prompt means it was wrong: the dialog asks). A jump
//!   host's question goes to the dialog (`askpass::is_the_hosts`);
//! - a host-key question, a confirmation and anything else: always the dialog;
//! - a notice (`SSH_ASKPASS_PROMPT=none`): nothing to answer.

use serde::Serialize;
use skein::askpass::{self, Kind, Request, Server, Source};
use skein::secrets::{Keychain, Store};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// How long a dialog waits for the user before ssh is told there is no answer.
const DIALOG_TIMEOUT: Duration = Duration::from_secs(300);

struct Ctx {
    alias: String,
    secret: Option<String>,
    /// What ssh connects to, for the account its prompts name.
    to: To,
    /// The window whose tab opened the session: its prompts are asked there (SKEIN-19).
    window: String,
    /// The stored secrets sent on this connection, by name: each once.
    used: HashSet<String>,
    /// Nobody is there to ask (a keep-up tunnel's new try, SKEIN-29): the keychain still answers
    /// once, a prompt that would open the dialog gets no answer.
    quiet: bool,
    /// A debug connection's file (SKEIN-17): each prompt's wording and where it was answered
    /// are noted there, never the answer.
    debug: Option<skein::logging::debug::DebugFile>,
}

/// A target and the `-o` options ssh gets with it.
#[derive(Clone)]
pub struct To {
    pub target: String,
    pub options: Vec<(String, String)>,
}

pub struct Reply {
    answer: String,
    remember: bool,
}

#[derive(Default)]
pub struct Prompts {
    server: Mutex<Option<Server>>,
    /// Why askpass or the keychain cannot be used, if so.
    pub server_error: Mutex<Option<String>>,
    keychain_error: Mutex<Option<String>>,
    sessions: Mutex<HashMap<String, Ctx>>,
    pending: Mutex<HashMap<u64, mpsc::Sender<Reply>>>,
    /// The questions not answered yet, with the window each was sent to: a window that starts
    /// listening late (a Files tab restored in front asks as the page loads) fetches them.
    waiting: Mutex<HashMap<u64, (String, PromptEvent)>>,
    next: AtomicU64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptEvent {
    id: u64,
    alias: String,
    /// ssh's own words, shown as they are; empty when Skein asks itself (`words`).
    prompt: String,
    words: Option<Words>,
    kind: Kind,
    /// "Remember in keychain" is offered.
    can_remember: bool,
}

/// What the dialog says when Skein asks itself (FTP, a database): its parts, drawn each its own way.
#[derive(Clone, Default, Serialize)]
pub struct Words {
    title: String,
    /// What went wrong the last time.
    error: Option<String>,
    text: Option<String>,
    /// A warning.
    note: Option<String>,
    /// A fingerprint, to compare letter by letter.
    code: Option<String>,
}

impl Words {
    /// A login: at `name` (a saved host's, or `user@host` itself), refused before with `refused`.
    pub fn password(name: &str, user: &str, host: &str, refused: Option<&str>, note: Option<&str>) -> Words {
        Words {
            title: format!("Log in to {name}"),
            error: refused.map(|r| format!("The server refused the login: {}.", r.trim().trim_end_matches('.'))),
            text: (name != format!("{user}@{host}")).then(|| format!("As {user} on {host}.")),
            note: note.map(str::to_string),
            code: None,
        }
    }

    /// A certificate Skein cannot check, or not the one trusted before; `kept`: for how long a yes holds.
    pub fn certificate(name: &str, reason: &str, changed: bool, fingerprint: &str, kept: &str) -> Words {
        let reason = reason.trim().trim_end_matches('.');
        let (title, text, note) = if changed {
            let note = "It is not the one you trusted before. Someone may be in between.".to_string();
            (format!("{name}: the certificate has changed"), format!("Kairo cannot check the new one: {reason}. If you trust it, {kept}."), Some(note))
        } else {
            (format!("Trust the certificate of {name}?"), format!("Kairo cannot check it: {reason}. If you trust it, {kept}."), None)
        };
        Words { title, error: None, text: Some(text), note, code: Some(format!("SHA-256 {fingerprint}")) }
    }
}

/// Starts the askpass server; prompts reach the window as `askpass-prompt` events.
pub fn start(app: &AppHandle) {
    let state = app.state::<Prompts>();
    // Beside the start: a Linux desktop without a Secret Service can take its time to say so.
    let probe = app.clone();
    std::thread::spawn(move || {
        let error = Keychain.available().err();
        *probe.state::<Prompts>().keychain_error.lock().unwrap() = error;
    });
    let handle = app.clone();
    let handler: askpass::Handler = Arc::new(move |req| answer(&handle, req));
    match Server::start(&askpass::runtime_dir(), handler) {
        Ok(s) => *state.server.lock().unwrap() = Some(s),
        Err(e) => *state.server_error.lock().unwrap() = Some(format!("the askpass socket could not be opened: {e}")),
    }
}

impl Prompts {
    /// The environment for an ssh session that uses skein's prompts; registers its token.
    pub fn env_for(&self, alias: &str, to: To, secret: Option<String>, window: &str) -> Result<Vec<(String, String)>, String> {
        let server = self.server.lock().unwrap();
        let server = server.as_ref().ok_or_else(|| self.server_error.lock().unwrap().clone().unwrap_or_default())?;
        // In an AppImage, our own path is inside its mount, which ssh (started with the
        // AppImage's environment undone, `skein::pty::appimage_env_fixes`) cannot run on its
        // own: the image file itself sets up and runs the helper.
        let exe = match std::env::var_os("APPIMAGE").filter(|_| std::env::var_os("APPDIR").is_some()) {
            Some(image) => std::path::PathBuf::from(image),
            None => std::env::current_exe().map_err(|e| format!("Kairo's own path: {e}"))?,
        };
        let token = askpass::token().map_err(|e| e.to_string())?;
        self.sessions.lock().unwrap().insert(token.clone(), Ctx { alias: alias.to_string(), secret, to, window: window.to_string(), used: HashSet::new(), quiet: false, debug: None });
        Ok(vec![
            ("SSH_ASKPASS".into(), exe.display().to_string()),
            ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
            (askpass::ENV_SOCKET.into(), server.socket.display().to_string()),
            (askpass::ENV_TOKEN.into(), token),
        ])
    }

    /// Notes this session's prompts in its debug file (SKEIN-17).
    pub fn note_to(&self, env: &[(String, String)], file: skein::logging::debug::DebugFile) {
        if let Some((_, t)) = env.iter().find(|(k, _)| k == askpass::ENV_TOKEN) {
            if let Some(ctx) = self.sessions.lock().unwrap().get_mut(t) {
                ctx.debug = Some(file);
            }
        }
    }

    /// This session's prompts never open the dialog (SKEIN-29).
    pub fn quiet(&self, env: &[(String, String)]) {
        if let Some((_, t)) = env.iter().find(|(k, _)| k == askpass::ENV_TOKEN) {
            if let Some(ctx) = self.sessions.lock().unwrap().get_mut(t) {
                ctx.quiet = true;
            }
        }
    }

    /// A session ended: its token answers nothing more.
    pub fn forget(&self, env: &[(String, String)]) {
        if let Some((_, t)) = env.iter().find(|(k, _)| k == askpass::ENV_TOKEN) {
            self.sessions.lock().unwrap().remove(t);
        }
    }
}

fn answer(app: &AppHandle, req: Request) -> Option<String> {
    let state = app.state::<Prompts>();
    let is_login = matches!(req.kind, Kind::Password | Kind::Passphrase);
    // `ssh -G`, before the lock: it may take a moment.
    let (to, named, alias) = {
        let sessions = state.sessions.lock().unwrap();
        let ctx = sessions.get(&req.token)?;
        (ctx.to.clone(), ctx.secret.clone(), ctx.alias.clone())
    };
    let account = is_login.then(|| skein::sshconfig::effective::resolve_with(&to.target, &to.options).ok()).flatten().and_then(|e| e.login_account());
    let own = is_login && askpass::is_the_hosts(&req.prompt, req.kind, account.as_deref());
    // Before the lock too: a locked keychain waits for the user.
    let secret = own.then(|| askpass::kept_as(&alias, named.as_deref(), req.kind, |n| matches!(Keychain.get(n), Ok(Some(_))))).flatten();
    let (from_store, window, debug) = {
        let mut sessions = state.sessions.lock().unwrap();
        let ctx = sessions.get_mut(&req.token)?;
        let debug = ctx.debug.clone();
        if let Some(d) = &debug {
            let _ = d.note(&format!("askpass ({:?}): {}", req.kind, req.prompt));
        }
        let src = askpass::source(req.kind, secret.is_some(), secret.as_ref().is_some_and(|n| ctx.used.contains(n)));
        if src == Source::Nothing {
            if let Some(d) = &debug {
                let _ = d.note("askpass: not asked (an empty answer)");
            }
            return Some(String::new());
        }
        if src == Source::Keychain {
            ctx.used.extend(secret.clone());
        }
        if src == Source::Dialog && ctx.quiet {
            if let Some(d) = &debug {
                let _ = d.note("askpass: not asked (nobody there: a tunnel's new try)");
            }
            return None;
        }
        (src == Source::Keychain, ctx.window.clone(), debug)
    };
    let note = |what: &str| {
        if let Some(d) = &debug {
            let _ = d.note(&format!("askpass: {what}"));
        }
    };
    if from_store {
        match secret.as_deref().map(|n| Keychain.get(n)) {
            Some(Ok(Some(v))) => {
                note("answered from the keychain");
                return Some(v);
            }
            Some(Err(e)) => eprintln!("skein: keychain: {e}"),
            _ => {}
        }
    }

    let keychain_ok = state.keychain_error.lock().unwrap().is_none();
    // Another host's answer, or a password where a passphrase is named, is not remembered as this host's login.
    let remember = own && keychain_ok && named.as_deref().is_none_or(|n| askpass::suits(n, req.kind));
    let reply = dialog(app, &window, &alias, &req.prompt, None, req.kind, remember);
    note(if reply.is_some() { "answered in Kairo's dialog" } else { "no answer (cancelled, or the dialog timed out)" });
    let reply = reply?;
    if reply.remember && remember {
        let mut name = askpass::remember_as(&alias, named.as_deref(), req.kind);
        // A name of its own for a password; a passphrase goes to no server, and is looked for by its name.
        if named.is_none() && req.kind == Kind::Password {
            match app.state::<crate::hosts::Hosts>().settings() {
                Ok(s) => name = askpass::free_name(&name, |n| s.names_login_elsewhere(&alias, n)),
                Err(e) => {
                    eprintln!("skein: {alias}'s password is not kept: hosts.toml: {e}");
                    return Some(reply.answer);
                }
            }
        }
        match Keychain.set(&name, &reply.answer) {
            // A passphrase kept beside a password is found by its name.
            Ok(()) if named.as_deref().is_some_and(|n| n != name) => {}
            Ok(()) => remember_setting(app, &alias, &name),
            Err(e) => eprintln!("skein: could not store {name} in the keychain: {e}"),
        }
    }
    Some(reply.answer)
}

/// Asks in Skein's dialog, in `window` (or the current one if it has closed), and waits for the
/// answer (300 s at most). None: cancelled, timed out, or no window to ask in.
fn dialog(app: &AppHandle, window: &str, alias: &str, prompt: &str, words: Option<Words>, kind: Kind, can_remember: bool) -> Option<Reply> {
    let state = app.state::<Prompts>();
    let id = state.next.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    state.pending.lock().unwrap().insert(id, tx);
    let event = PromptEvent { id, alias: alias.to_string(), prompt: prompt.to_string(), words, kind, can_remember };
    // Each page listens for its own prompts only.
    let Some(target) = app.get_webview_window(window).or_else(|| crate::windows::current(app)) else {
        state.pending.lock().unwrap().remove(&id);
        return None;
    };
    state.waiting.lock().unwrap().insert(id, (target.label().to_string(), event.clone()));
    if app.emit_to(target.label(), "askpass-prompt", event).is_err() {
        state.pending.lock().unwrap().remove(&id);
        state.waiting.lock().unwrap().remove(&id);
        return None;
    }
    let reply = rx.recv_timeout(DIALOG_TIMEOUT).ok();
    state.pending.lock().unwrap().remove(&id);
    state.waiting.lock().unwrap().remove(&id);
    reply
}

/// A question for a login with no askpass behind it (FTP, SKEIN-41; a database): a
/// password (`Kind::Password`; "Remember in keychain" offered when `remember` and the keychain
/// works) or a yes/no (`Kind::HostKey`, `Kind::Confirm`). Gives the answer and whether to remember
/// it; None when cancelled. It blocks: call it off the async runtime's workers (`spawn_blocking`).
pub fn ask(app: &AppHandle, window: &str, words: Words, kind: Kind, remember: bool) -> Option<(String, bool)> {
    let keychain_ok = app.state::<Prompts>().keychain_error.lock().unwrap().is_none();
    let offer = remember && keychain_ok && matches!(kind, Kind::Password | Kind::Passphrase);
    dialog(app, window, "", "", Some(words), kind, offer).map(|r| (r.answer, r.remember && offer))
}

/// Points the host's `login_secret` at the entry just stored, if it did not name one yet.
fn remember_setting(app: &AppHandle, alias: &str, name: &str) {
    let hosts = app.state::<crate::hosts::Hosts>();
    let Some(path) = &hosts.settings_path else { return };
    let current = hosts.settings().ok().and_then(|s| s.hosts.get(alias).and_then(|h| h.login_secret.clone()));
    if current.as_deref() != Some(name) {
        if let Err(e) = skein::settings::set_host_value(path, alias, "login_secret", Some(&serde_json::json!(name))) {
            eprintln!("skein: could not set login_secret for {alias}: {e}");
        }
        let _ = app.emit("hosts-changed", ());
    }
}

/// The questions sent to this window and not answered yet, oldest first: what a page that
/// started listening late has missed (the page skips the ones it has).
#[tauri::command]
pub fn askpass_waiting(window: tauri::WebviewWindow, state: State<'_, Prompts>) -> Vec<PromptEvent> {
    let mut out: Vec<PromptEvent> = state.waiting.lock().unwrap().values().filter(|(w, _)| w == window.label()).map(|(_, e)| e.clone()).collect();
    out.sort_by_key(|e| e.id);
    out
}

/// The dialog's answer; `answer: null` gives ssh no answer.
#[tauri::command]
pub fn askpass_answer(window: tauri::WebviewWindow, state: State<'_, Prompts>, id: u64, answer: Option<String>, remember: bool) {
    // Only the window that was asked answers.
    if state.waiting.lock().unwrap().get(&id).is_none_or(|(w, _)| w != window.label()) {
        return;
    }
    let tx = state.pending.lock().unwrap().remove(&id);
    if let (Some(tx), Some(answer)) = (tx, answer) {
        let _ = tx.send(Reply { answer, remember });
    }
    // No answer: dropping the sender wakes the waiting prompt with nothing.
}

/// Whether secrets can be used: `null` when they can, else why not.
#[tauri::command]
pub fn secrets_status(state: State<'_, Prompts>) -> Option<String> {
    state.keychain_error.lock().unwrap().clone()
}

/// Stores a secret in the keychain; it is never shown again, only replaced or deleted. This and the
/// next two off the main thread: a locked keychain waits for the user.
#[tauri::command(async)]
pub fn secret_set(name: String, value: String) -> Result<(), String> {
    Keychain.set(&name, &value)
}

#[tauri::command(async)]
pub fn secret_delete(name: String) -> Result<(), String> {
    Keychain.delete(&name)
}

/// Whether a secret of that name is stored (its value is not returned).
#[tauri::command(async)]
pub fn secret_exists(name: String) -> Result<bool, String> {
    Ok(Keychain.get(&name)?.is_some())
}

/// The names of the stored secrets, in order.
#[tauri::command(async)]
pub fn secrets_names() -> Result<Vec<String>, String> {
    Keychain.names()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialogs_words() {
        let w = Words::password("shop", "app", "192.0.2.7", None, None);
        assert_eq!((w.title.as_str(), w.text.as_deref(), w.error), ("Log in to shop", Some("As app on 192.0.2.7."), None));
        // A typed address says it all in the title; the server's own full stop is not doubled.
        let w = Words::password("me@192.0.2.7", "me", "192.0.2.7", Some("530 Login incorrect."), Some("Plain FTP."));
        assert_eq!((w.text, w.error.as_deref(), w.note.as_deref()), (None, Some("The server refused the login: 530 Login incorrect."), Some("Plain FTP.")));
        let w = Words::certificate("shop", "self-signed", true, "AA:BB", "it is kept for this host");
        assert!(w.title.contains("has changed") && w.note.is_some());
        assert_eq!(w.code.as_deref(), Some("SHA-256 AA:BB"));
    }
}
