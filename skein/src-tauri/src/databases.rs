//! Query tabs (SKEIN-68, docs/postgres/PROPOSAL.md): one connection for each tab
//! (`skein::db::Database`), opened when the tab is first shown and closed with it. A database
//! reached through an ssh host goes over a connection of Skein's own to that host
//! (`skein::tunnels::Master`), shared by the tabs that go the same way and closed with the last.
//!
//! A tab only reads until it is unlocked, and a new connection starts locked. On a host marked with
//! `warn` a change waits for Commit; elsewhere it is committed at once.
//!
//! A SQLite file is opened by itself too, from the files' half (docs/one-app/PLAN.md §9): its path
//! goes through that half's rules, a change always waits, and the history goes by the path.
//!
//! Nothing is ever run again by itself: a lost connection is reported, and the tab asks for a new
//! one with `db_open` when the user says so.

use crate::files::ask;
use crate::hosts::Hosts;
use crate::prompts::{Prompts, Words};
use serde::{Deserialize, Serialize};
use skein::askpass::Kind;
use skein::db::browse::{Ask, Keys, Names, Objects, Page, Relations, Schema, Structure};
use skein::db::shape::Shape;
use skein::db::postgres::{PgParams, Postgres, Route, Tls};
use skein::db::sqlite::{Sqlite, SqliteParams};
pub use skein::db::held::{keep_own, while_free};
use skein::db::export::{Format, What};
use skein::db::{self, Checked, Database, DbError, Rows, Way, Written};
use skein::secrets::{Keychain, Store as _};
use skein::store::queries::{Outcome, Ran, Whose};
use skein::tunnels::{Login, Master};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tauri::async_runtime::Mutex as AsyncMutex;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// As a tunnel's: a login may wait for someone to answer.
const LOGIN_WAIT: Duration = Duration::from_secs(180);
/// Rows a tab may ask for at most.
const MAX_ROWS: usize = 10_000;
/// Rows of a table shown at a time.
const PAGE: usize = 500;
const TRIES: usize = 5;

/// Skein's connection to an ssh host that databases are reached through.
struct Link {
    host: String,
    master: Mutex<Master>,
    sock: PathBuf,
    env: Vec<(String, String)>,
    app: AppHandle,
    next: AtomicU64,
}

impl Link {
    fn ended(&self) -> bool {
        self.master.lock().unwrap().ended().is_some()
    }

    fn stop(&self) {
        self.master.lock().unwrap().stop();
        self.app.state::<Prompts>().forget(&self.env);
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Open {
    window: String,
    /// The saved host, or the file.
    whose: Whose,
    keeps_history: bool,
    db: Arc<Database>,
    link: Option<Arc<Link>>,
    /// The history's number of the change that waits.
    waiting: Mutex<Option<i64>>,
    /// The rows an export has written so far, while one goes on.
    exported: Mutex<Option<Arc<AtomicU64>>>,
}

impl Open {
    /// How long a change waits for Commit on this host; None: it is committed at once. A host whose
    /// settings cannot be read is taken for one with a warning.
    /// In a file opened by itself it always waits.
    fn wait(&self, hosts: &Hosts) -> Option<Duration> {
        let Whose::Host(id) = &self.whose else { return Some(self.db.patience()) };
        let name = hosts.with_store(|s| s.get(id)).ok().flatten().map(|c| c.name);
        let warn = name.and_then(|n| {
            let settings = hosts.settings().ok()?;
            Some(hosts.resolve(&settings, &n).iter().find(|r| r.key == "warn").is_some_and(|r| r.value.as_bool() == Some(true)))
        });
        warn.unwrap_or(true).then(|| self.db.patience())
    }

    /// Notes a statement in the host's history. The history is a convenience: it stops nothing.
    fn note(&self, app: &AppHandle, typed: &str, ms: u64, outcome: Outcome, rows: usize, more: bool) -> Option<i64> {
        if !self.keeps_history {
            return None;
        }
        app.state::<Hosts>().with_store(|s| s.record_query(&self.whose, typed, ms, outcome, rows, more)).unwrap_or_else(|e| {
            eprintln!("skein: the query history: {e}");
            None
        })
    }
}

/// How a statement that failed is noted.
fn outcome_of(e: &DbError) -> Outcome {
    match e {
        DbError::Stopped => Outcome::Stopped,
        DbError::Unknown { .. } => Outcome::Unknown,
        _ => Outcome::Failed,
    }
}

type LinkSlot = Arc<AsyncMutex<Weak<Link>>>;

#[derive(Default)]
pub struct Databases {
    open: Mutex<HashMap<u64, Arc<Open>>>,
    links: Mutex<HashMap<String, LinkSlot>>,
    next: AtomicU64,
}

impl Databases {
    fn get(&self, id: u64) -> Result<Arc<Open>, DbError> {
        self.open.lock().unwrap().get(&id).cloned().ok_or_else(|| DbError::Ended { message: "this tab has no connection".into() })
    }

    /// Quitting. The ssh connections are ended here: a statement still running may hold one.
    pub fn shutdown_all(&self) {
        for o in self.take(|_| true) {
            if let Some(l) = &o.link {
                l.stop();
            }
        }
    }

    /// A window closed: its tabs' connections with it.
    pub fn close_window(&self, label: &str) {
        let gone = self.take(|o| o.window == label);
        if !gone.is_empty() {
            // Ending an ssh connection waits for ssh.
            tauri::async_runtime::spawn_blocking(move || drop(gone));
        }
    }

    /// The next connection makes an ssh connection of its own instead of taking the one `gone` came
    /// through: the user leaves a connection that does not answer, and ssh may be what is dead.
    fn leave_link(&self, gone: &Arc<Link>) {
        for slot in self.links.lock().unwrap().values() {
            // Taken: a new one is being made just then.
            if let Ok(mut held) = slot.try_lock() {
                if held.upgrade().is_some_and(|l| Arc::ptr_eq(&l, gone)) {
                    *held = Weak::new();
                }
            }
        }
    }

    fn take(&self, which: impl Fn(&Open) -> bool) -> Vec<Arc<Open>> {
        let mut open = self.open.lock().unwrap();
        let ids: Vec<u64> = open.iter().filter(|(_, o)| which(o)).map(|(id, _)| *id).collect();
        ids.iter().filter_map(|id| open.remove(id)).collect()
    }
}

fn other(message: impl std::fmt::Display) -> DbError {
    DbError::Other { message: message.to_string() }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, DbError> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(other)
}

/// The connection to `via`, opened (its login in Skein's dialog, in that window) unless one is up.
/// Two tabs that open at once wait for the same login.
async fn link(app: &AppHandle, window: &str, via: &str) -> Result<Arc<Link>, DbError> {
    let slot = app.state::<Databases>().links.lock().unwrap().entry(via.to_string()).or_default().clone();
    let mut held = slot.lock().await;
    if let Some(l) = held.upgrade() {
        let (l, ended) = blocking(move || {
            let e = l.ended();
            (l, e)
        })
        .await?;
        if !ended {
            return Ok(l);
        }
    }
    let env = crate::tunnels::login_env(app, &app.state::<Hosts>(), via, window);
    let options = app.state::<Hosts>().run_options(via);
    let n = app.state::<Databases>().next.fetch_add(1, Ordering::Relaxed);
    let (app2, host, env2) = (app.clone(), via.to_string(), env.clone());
    let made = blocking(move || {
        let dir = skein::control::socket_dir().ok_or("the connections have no folder")?;
        crate::tunnels::private_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let sock = dir.join(format!("d-{}-{n}", std::process::id()));
        let mut master = Master::start_with(&host, &sock, None, &env2, Login::Asked, &options)?;
        master.wait_ready(LOGIN_WAIT, &|| false)?;
        Ok::<_, String>(Link { host, master: Mutex::new(master), sock, env: env2, app: app2, next: AtomicU64::new(0) })
    })
    .await?;
    match made {
        Ok(l) => {
            let l = Arc::new(l);
            *held = Arc::downgrade(&l);
            Ok(l)
        }
        Err(e) => {
            app.state::<Prompts>().forget(&env);
            Err(other(format!("{via}: {e}")))
        }
    }
}

/// The way to the server: directly, through ssh, or by its socket file (the ssh host's, brought
/// here by the link).
async fn route(app: &AppHandle, window: &str, p: &PgParams) -> Result<(Route, Option<Arc<Link>>), DbError> {
    let Some(via) = &p.via else {
        return Ok((p.socket().map_or(Route::Direct, |s| Route::Socket(s.into())), None));
    };
    let l = link(app, window, via).await?;
    let Some(remote) = p.socket() else {
        return Ok((Route::Ssh { host: l.host.clone(), sock: l.sock.clone() }, Some(l)));
    };
    let l2 = l.clone();
    let local = blocking(move || {
        let local = l2.sock.with_file_name(format!("{}-{}", l2.sock.file_name().and_then(|n| n.to_str()).unwrap_or("d"), l2.next.fetch_add(1, Ordering::Relaxed)));
        l2.master.lock().unwrap().forward_socket(&local, &remote).map(|()| local)
    })
    .await?
    .map_err(other)?;
    Ok((Route::Socket(local), Some(l)))
}

/// What the user gave while connecting, to be kept by whoever knows the host.
#[derive(Default)]
struct Given {
    /// A password that worked, to be remembered.
    password: Option<String>,
    /// A certificate trusted now.
    pin: Option<String>,
}

/// Who asks, for the dialogs: the host's name, and whether what is given can be kept for it.
struct Asker<'a> {
    app: &'a AppHandle,
    window: &'a str,
    title: &'a str,
    saved: bool,
}

/// Connects and logs in, asking as FTP does: the password given or kept first, none at all when
/// there is none (a server may not want one), then the dialog; a certificate that cannot be
/// checked is shown with its fingerprint and trusted only if the user says so.
async fn connect(a: Asker<'_>, p: &PgParams, mut password: Option<String>, mut pin: Option<String>) -> Result<(Postgres, Option<Arc<Link>>, Given), DbError> {
    let (route, link) = route(a.app, a.window, p).await?;
    let mut given = Given::default();
    let mut remember = false;
    for _ in 0..TRIES {
        let sent = password.is_some();
        match Postgres::connect(p, route.clone(), password.as_deref(), pin.as_deref()).await {
            Ok(c) => {
                given.password = password.filter(|_| remember);
                return Ok((c, link, given));
            }
            Err(DbError::Login { message }) => {
                let clear = p.via.is_none() && p.tls != Tls::Require && p.socket().is_none();
                let words = Words::password(a.title, &p.user, &p.host, sent.then_some(message.as_str()), clear.then_some("The connection may not be encrypted."));
                let (pw, keep) = ask(a.app, a.window, words, Kind::Password, a.saved).await.ok_or_else(|| other("no password: not connected"))?;
                password = Some(pw);
                remember = keep;
            }
            Err(DbError::Certificate { fingerprint, reason, changed }) => {
                let words = Words::certificate(a.title, &reason, changed, &fingerprint, "it is kept for this host");
                match ask(a.app, a.window, words, Kind::HostKey, false).await {
                    Some((yes, _)) if yes.trim().eq_ignore_ascii_case("yes") => {
                        given.pin = Some(fingerprint.clone());
                        pin = Some(fingerprint);
                    }
                    _ => return Err(other("the certificate was not trusted: not connected")),
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(other("not connected: too many tries"))
}

/// A database host's fields, by its kind.
enum Params {
    Postgres(PgParams),
    Sqlite(SqliteParams),
}

impl Params {
    fn read(kind: &str, params: serde_json::Value) -> Result<Params, String> {
        match kind {
            "postgres" => serde_json::from_value(params).map(Params::Postgres).map_err(|e| e.to_string()),
            "sqlite" => serde_json::from_value(params).map(Params::Sqlite).map_err(|e| e.to_string()),
            _ => Err("it is not a database".into()),
        }
    }

    fn history(&self) -> bool {
        match self {
            Params::Postgres(p) => p.history,
            Params::Sqlite(p) => p.history,
        }
    }
}

/// A saved database host: its id and fields.
fn saved(app: &AppHandle, host: &str) -> Result<(String, Params), String> {
    app.state::<Hosts>().with_store(|s| match s.by_name(host)? {
        Some(c) => Ok((c.id, Params::read(&c.kind, c.params).map_err(|e| format!("{host}'s fields: {e}"))?)),
        None => Err(format!("there is no host {host} in Kairo")),
    })
}

/// Opens a saved or a tested database. A file asks for no login.
async fn open_as(a: Asker<'_>, p: &Params, password: Option<String>, pin: Option<String>) -> Result<(Database, Option<Arc<Link>>, Given), DbError> {
    match p {
        Params::Postgres(p) => {
            let (c, link, given) = connect(a, p, password, pin).await?;
            Ok((Database::Postgres(Box::new(c)), link, given))
        }
        Params::Sqlite(p) => Ok((Database::Sqlite(Sqlite::open(p).await?), None, Given::default())),
    }
}

fn credential(app: &AppHandle, id: &str, role: &str) -> Option<String> {
    app.state::<Hosts>().with_store(|s| s.credential(id, role)).ok().flatten()
}

/// The password kept for a host, off the async workers: a locked keychain waits for the user.
async fn stored_password(app: &AppHandle, id: &str) -> Option<String> {
    let name = credential(app, id, "password")?;
    blocking(move || Keychain.get(&name).ok().flatten()).await.ok().flatten()
}

/// Keeps a password in the keychain and a certificate's fingerprint in the store (D8), for the
/// host `id`.
async fn keep(app: &AppHandle, id: &str, given: Given) -> Result<(), String> {
    if let Some(pin) = &given.pin {
        app.state::<Hosts>().with_store(|s| s.set_credential(id, "cert_pin", Some(pin)))?;
    }
    if let Some(pw) = given.password {
        // The id, not the name: a renamed host keeps it, and no two hosts share it.
        let name = format!("database-{}", id.to_ascii_lowercase());
        let n = name.clone();
        blocking(move || Keychain.set(&n, &pw)).await.map_err(|e| e.to_string())?.map_err(|e| format!("the password is not in the keychain: {e}"))?;
        app.state::<Hosts>().with_store(|s| s.set_credential(id, "password", Some(&name)))?;
    }
    Ok(())
}

/// A tab's connection.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    id: u64,
    about: db::About,
    /// The connection is up, but something asked for could not be kept.
    note: Option<String>,
}

/// Opens a saved database for a tab, or a SQLite file by its path.
#[tauri::command]
pub async fn db_open(window: WebviewWindow, app: AppHandle, host: Option<String>, file: Option<String>) -> Result<Opened, DbError> {
    let (whose, keeps_history, db, link, note) = match (host, file) {
        (Some(host), None) => {
            let (id, p) = saved(&app, &host).map_err(other)?;
            let (password, pin) = (stored_password(&app, &id).await, credential(&app, &id, "cert_pin"));
            let asker = Asker { app: &app, window: window.label(), title: &host, saved: true };
            let (db, link, given) = open_as(asker, &p, password, pin).await?;
            let what = if given.password.is_some() { "password" } else { "certificate" };
            // Another server's by now: what was given is not for it.
            let same = match &p {
                Params::Postgres(p) if given.password.is_some() || given.pin.is_some() => app.state::<Hosts>().still_has(&id, p),
                _ => Ok(()),
            };
            let note = match same {
                Ok(()) => keep(&app, &id, given).await.err(),
                Err(e) => Some(format!("the {what} is not kept: {e}")),
            };
            // For Quick connect's recents, as any host opened.
            let _ = app.state::<Hosts>().record_open(&host);
            (Whose::Host(id), p.history(), db, link, note)
        }
        (None, Some(file)) => {
            let at = app.clone();
            let p = SqliteParams { file: blocking(move || file_of(&at, &file)).await??, history: true };
            let db = Sqlite::open(&p).await?;
            (Whose::File(p.file), true, Database::Sqlite(db), None, None)
        }
        _ => return Err(other("a host or a file is needed")),
    };
    let db = Arc::new(db);
    let about = db.about();
    let state = app.state::<Databases>();
    let n = state.next.fetch_add(1, Ordering::Relaxed) + 1;
    state.open.lock().unwrap().insert(n, Arc::new(Open { window: window.label().into(), whose, keeps_history, db, link, waiting: Mutex::default(), exported: Mutex::default() }));
    // The window went while it was connecting.
    if app.get_webview_window(window.label()).is_none() {
        state.close_window(window.label());
    }
    Ok(Opened { id: n, about, note })
}

/// The whole path of a file the page names, if it may read it and it is a SQLite database.
fn file_of(app: &AppHandle, file: &str) -> Result<String, DbError> {
    let path = crate::windows::may_read(app, file).map_err(other)?;
    if !is_sqlite(&path) {
        return Err(DbError::NotDatabase { message: format!("{} is not a SQLite database, or it is encrypted", path.display()) });
    }
    path.to_str().map(str::to_string).ok_or_else(|| other(format!("{}: this path is not UTF-8", path.display())))
}

/// Whether a file starts as SQLite's do; one that is open here already does.
fn is_sqlite(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut start = [0u8; 16];
    let mut read = false;
    let free = while_free(path, &mut || read = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok());
    !free || (read && &start == b"SQLite format 3\0")
}

/// Has the database read a statement without running it.
#[tauri::command]
pub async fn db_check(state: State<'_, Databases>, id: u64, sql: String) -> Result<Checked, DbError> {
    let o = state.get(id)?;
    o.db.check(&sql).await
}

/// Runs one statement, reading only, and notes it in the host's history. `values`: what its `$1`,
/// `$2`… stand for, sent apart from it. `typed`: the statement as the user wrote it, with
/// `{{ask:Label}}` in the values' places; the history keeps that one, and never the values.
///
/// Every direct run of a saved query comes here (PROPOSAL.md §10), whatever the tab may do.
///
/// `shape`: a result's own query again, sorted or filtered by its columns. The history does not note it: the user
/// wrote no statement.
#[tauri::command]
pub async fn db_read(app: AppHandle, state: State<'_, Databases>, id: u64, sql: String, typed: String, values: Vec<Option<String>>, limit: usize, shape: Option<Shape>) -> Result<Rows, DbError> {
    let o = state.get(id)?;
    if let Some(shape) = shape {
        let limit = limit.clamp(1, MAX_ROWS);
        return o.db.read(&o.db.shaped(&sql, &shape, limit)?, &values, limit).await;
    }
    let started = Instant::now();
    let out = o.db.read(&sql, &values, limit.clamp(1, MAX_ROWS)).await;
    match &out {
        Ok(r) => o.note(&app, &typed, r.elapsed_ms, Outcome::Done, r.rows.len(), r.more),
        Err(e) => o.note(&app, &typed, started.elapsed().as_millis() as u64, outcome_of(e), 0, false),
    };
    out
}

// ----- Writing (PROPOSAL.md §2, P6) -----

/// How many seconds a change will wait for Commit on this tab's host; none: it is committed at once.
#[tauri::command]
pub fn db_waits(app: AppHandle, state: State<'_, Databases>, id: u64) -> Result<Option<u64>, DbError> {
    Ok(state.get(id)?.wait(&app.state::<Hosts>()).map(|w| w.as_secs()))
}

/// The user lets this tab change data, until it is locked, closed or connected again.
#[tauri::command]
pub async fn db_unlock(state: State<'_, Databases>, id: u64) -> Result<(), DbError> {
    let o = state.get(id)?;
    o.db.unlock().await
}

/// Only reading again. A change that waits is rolled back.
#[tauri::command]
pub async fn db_lock(state: State<'_, Databases>, id: u64) -> Result<(), DbError> {
    let o = state.get(id)?;
    *o.waiting.lock().unwrap() = None;
    o.db.lock().await
}

/// A statement that may change data: its fields are those of [`db_read`].
#[derive(Deserialize)]
pub struct Change {
    sql: String,
    typed: String,
    values: Vec<Option<String>>,
    limit: usize,
    /// The user agreed to run it outside a transaction.
    outside: bool,
}

/// Runs one statement that may change data; the core refuses it in a locked tab.
#[tauri::command]
pub async fn db_write(app: AppHandle, state: State<'_, Databases>, id: u64, change: Change) -> Result<Written, DbError> {
    let Change { sql, typed, values, limit, outside } = change;
    let o = state.get(id)?;
    let started = Instant::now();
    let way = Way { outside, wait: if outside { None } else { o.wait(&app.state::<Hosts>()) } };
    let out = o.db.write(&sql, &values, limit.clamp(1, MAX_ROWS), &way).await;
    match &out {
        Ok(w) => {
            let rows = w.changed.map_or(w.rows.rows.len(), |n| n as usize);
            let outcome = if w.waits_ms.is_some() { Outcome::RolledBack } else { Outcome::Done };
            let n = o.note(&app, &typed, w.rows.elapsed_ms, outcome, rows, w.changed.is_none() && w.rows.more);
            *o.waiting.lock().unwrap() = n.filter(|_| w.waits_ms.is_some());
        }
        // Asked in vain while a change waits: it did not run.
        Err(DbError::Waits { .. }) => {}
        Err(e) => {
            o.note(&app, &typed, started.elapsed().as_millis() as u64, outcome_of(e), 0, false);
        }
    }
    out
}

/// Commits the change that waits.
#[tauri::command]
pub async fn db_commit(app: AppHandle, state: State<'_, Databases>, id: u64) -> Result<(), DbError> {
    let o = state.get(id)?;
    let out = o.db.commit().await;
    if matches!(out, Err(DbError::Waits { .. })) {
        return out;
    }
    let noted = o.waiting.lock().unwrap().take();
    let became = match &out {
        Ok(()) => Some(Outcome::Done),
        Err(DbError::Unknown { .. }) => Some(Outcome::Unknown),
        Err(_) => None,
    };
    if let (Some(n), Some(became)) = (noted, became) {
        if let Err(e) = app.state::<Hosts>().with_store(|s| s.settle_query(&o.whose, n, became)) {
            eprintln!("skein: the query history: {e}");
        }
    }
    out
}

/// Rolls back the change that waits; without one it does nothing.
#[tauri::command]
pub async fn db_roll_back(state: State<'_, Databases>, id: u64) -> Result<(), DbError> {
    let o = state.get(id)?;
    *o.waiting.lock().unwrap() = None;
    o.db.roll_back().await
}

// ----- Export -----

/// An export that is done.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    rows: u64,
    /// The file's name, for the tab to say.
    file: String,
    elapsed_ms: u64,
}

/// Writes all the rows of a query or a table to a file the user chooses here (the page never names
/// a path), reading only; none when the user closes the panel. `name`: what to call the file.
#[tauri::command]
pub async fn db_export(window: WebviewWindow, state: State<'_, Databases>, id: u64, what: What, format: Format, name: String) -> Result<Option<Exported>, DbError> {
    let o = state.get(id)?;
    let (kind, end) = match format {
        Format::Csv => ("CSV", "csv"),
        Format::Json => ("JSON", "json"),
    };
    let name: String = name.chars().map(|c| if c.is_control() || "/\\:".contains(c) { '-' } else { c }).take(80).collect();
    let picked = window.dialog().file().set_parent(&window).set_title(format!("Export as {kind}")).set_file_name(format!("{name}.{end}")).add_filter(kind, &[end]).blocking_save_file();
    let Some(path) = picked else { return Ok(None) };
    let path = path.into_path().map_err(other)?;
    let started = Instant::now();
    let count = Arc::new(AtomicU64::new(0));
    *o.exported.lock().unwrap() = Some(count.clone());
    let out = o.db.export(&what, format, &path, count).await;
    *o.exported.lock().unwrap() = None;
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    out.map(|rows| Some(Exported { rows, file, elapsed_ms: started.elapsed().as_millis() as u64 }))
}

/// The rows the export under way has written; none: there is none, or its file is being chosen.
#[tauri::command]
pub fn db_progress(state: State<'_, Databases>, id: u64) -> Option<u64> {
    let o = state.get(id).ok()?;
    let count = o.exported.lock().unwrap();
    count.as_ref().map(|c| c.load(Ordering::Relaxed))
}

// What the database holds (PROPOSAL.md §3): asked for as the tab shows it, and never in the
// history, which is of statements the user wrote.

#[tauri::command]
pub async fn db_schemas(state: State<'_, Databases>, id: u64) -> Result<Vec<Schema>, DbError> {
    let o = state.get(id)?;
    o.db.schemas().await
}

#[tauri::command]
pub async fn db_objects(state: State<'_, Databases>, id: u64, schema: String) -> Result<Objects, DbError> {
    let o = state.get(id)?;
    o.db.objects(&schema).await
}

#[tauri::command]
pub async fn db_find(state: State<'_, Databases>, id: u64, text: String) -> Result<Objects, DbError> {
    let o = state.get(id)?;
    o.db.find(&text).await
}

#[tauri::command]
pub async fn db_structure(state: State<'_, Databases>, id: u64, schema: String, name: String) -> Result<Structure, DbError> {
    let o = state.get(id)?;
    o.db.structure(&schema, &name).await
}

/// Foreign keys as the tab draws them: around a table, or a whole schema's.
#[tauri::command]
pub async fn db_relations(state: State<'_, Databases>, id: u64, schema: String, name: Option<String>) -> Result<Relations, DbError> {
    let o = state.get(id)?;
    o.db.relations(&schema, name.as_deref()).await
}

/// A table's primary key and its own foreign keys, for its rows shown as records.
#[tauri::command]
pub async fn db_keys(state: State<'_, Databases>, id: u64, schema: String, name: String) -> Result<Keys, DbError> {
    let o = state.get(id)?;
    o.db.keys(&schema, &name).await
}

/// A page of a table's rows, reading only.
#[tauri::command]
pub async fn db_page(state: State<'_, Databases>, id: u64, ask: Ask) -> Result<Page, DbError> {
    let o = state.get(id)?;
    o.db.page(&ask, PAGE).await
}

/// Names for the editor to complete; none while a statement runs.
#[tauri::command]
pub async fn db_names(state: State<'_, Databases>, id: u64, schema: Option<String>, prefix: String) -> Result<Option<Names>, DbError> {
    let o = state.get(id)?;
    o.db.names(schema.as_deref(), &prefix).await
}

#[tauri::command]
pub async fn db_columns(state: State<'_, Databases>, id: u64, table: String) -> Result<Option<Names>, DbError> {
    let o = state.get(id)?;
    o.db.columns_of(&table).await
}

#[tauri::command]
pub async fn db_stop(state: State<'_, Databases>, id: u64) -> Result<(), DbError> {
    let o = state.get(id)?;
    o.db.stop().await
}

/// Why a tab's connection has ended, if it has: asked now and then by the tab, so a lost
/// connection shows before the next statement. Off the main thread: a file's folder may be slow.
#[tauri::command(async)]
pub fn db_ended(state: State<'_, Databases>, id: u64) -> Option<String> {
    match state.get(id) {
        Ok(o) => o.db.ended(),
        Err(e) => Some(e.to_string()),
    }
}

/// The tab closed, or is about to connect again (`again`). A statement still running is stopped.
/// Connecting again does not wait for that: a server that is gone does not answer.
#[tauri::command]
pub async fn db_close(state: State<'_, Databases>, id: u64, again: Option<bool>) -> Result<(), String> {
    let gone = state.open.lock().unwrap().remove(&id);
    let Some(o) = gone else { return Ok(()) };
    let again = again == Some(true);
    if let (true, Some(l)) = (again, &o.link) {
        if o.db.ended().is_none() {
            state.leave_link(l);
        }
    }
    let end = async move {
        let _ = o.db.stop().await;
        let _ = blocking(move || drop(o)).await;
    };
    if again {
        tauri::async_runtime::spawn(end);
    } else {
        end.await;
    }
    Ok(())
}

/// What a test of the host dialog's fields says.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tested {
    about: db::About,
    elapsed_ms: u64,
    /// The certificate the user trusted while testing, for `db_keep` once the host is saved.
    pin: Option<String>,
}

/// The host dialog's Test: connects with the fields as they are, and closes. Nothing is kept.
/// `id`: the host being edited, whose kept password is used when none is typed.
#[tauri::command]
pub async fn db_test(window: WebviewWindow, app: AppHandle, name: String, kind: String, params: serde_json::Value, password: Option<String>, id: Option<String>) -> Result<Tested, DbError> {
    let p = Params::read(&kind, params).map_err(other)?;
    let password = match (password.filter(|p| !p.is_empty()), &id) {
        (None, Some(id)) => stored_password(&app, id).await,
        (typed, _) => typed,
    };
    let pin = id.as_deref().and_then(|id| credential(&app, id, "cert_pin"));
    let title = match (name.trim(), &p) {
        ("", Params::Postgres(p)) => p.host.clone(),
        ("", Params::Sqlite(p)) => p.file.clone(),
        (name, _) => name.to_string(),
    };
    let started = Instant::now();
    let (c, link, given) = open_as(Asker { app: &app, window: window.label(), title: &title, saved: false }, &p, password, pin).await?;
    let (about, elapsed_ms) = (c.about(), started.elapsed().as_millis() as u64);
    drop(c);
    let _ = blocking(move || drop(link)).await;
    Ok(Tested { about, elapsed_ms, pin: given.pin })
}

/// Chooses a database file for the host dialog; none when the user closes the panel. Any name will
/// do: programs give their SQLite files all kinds.
#[tauri::command]
pub async fn db_pick_file(window: WebviewWindow) -> Result<Option<String>, String> {
    let picked = window.dialog().file().set_parent(&window).set_title("SQLite database").blocking_pick_file();
    let Some(path) = picked else { return Ok(None) };
    let path = path.into_path().map_err(|e| e.to_string())?;
    path.to_str().map(|p| Some(p.to_string())).ok_or_else(|| format!("{}: this path is not UTF-8", path.display()))
}

/// Keeps what the host dialog was given for a host just saved. `forget`: what was kept is for another
/// server, and goes first.
#[tauri::command]
pub async fn db_keep(app: AppHandle, id: String, password: Option<String>, pin: Option<String>, forget: Option<bool>) -> Result<(), String> {
    let c = app.state::<Hosts>().with_store(|s| s.get(&id))?.ok_or("that host is gone")?;
    if c.kind != "postgres" {
        return Err(format!("{} is not a database", c.name));
    }
    if forget == Some(true) {
        let name = credential(&app, &id, "password");
        app.state::<Hosts>().with_store(|s| s.set_credential(&id, "password", None).and_then(|()| s.set_credential(&id, "cert_pin", None)))?;
        if let Some(name) = name {
            let n = name.clone();
            if let Err(e) = blocking(move || Keychain.delete(&n)).await.unwrap_or_else(|e| Err(e.to_string())) {
                eprintln!("skein: {}'s password is still in the keychain ({name}): {e}", c.name);
            }
        }
    }
    keep(&app, &id, Given { password: password.filter(|p| !p.is_empty()), pin }).await
}

/// Whether a password is kept for the host, for its dialog.
#[tauri::command]
pub fn db_has_password(app: AppHandle, id: String) -> bool {
    credential(&app, &id, "password").is_some()
}

/// Whose history the page asks for. A file's goes by its whole path, also once it is gone.
fn whose(app: &AppHandle, host: Option<String>, file: Option<String>) -> Result<Whose, String> {
    match (host, file) {
        (Some(host), None) => Ok(Whose::Host(saved(app, &host)?.0)),
        (None, Some(file)) => Ok(Whose::File(crate::windows::may_read(app, &file).ok().and_then(|p| p.to_str().map(str::to_string)).unwrap_or(file))),
        _ => Err("a host or a file is needed".into()),
    }
}

/// The query history of a host or a file, the last first.
#[tauri::command]
pub fn db_history(app: AppHandle, host: Option<String>, file: Option<String>) -> Result<Vec<Ran>, String> {
    let whose = whose(&app, host, file)?;
    app.state::<Hosts>().with_store(|s| s.queries(&whose))
}

#[tauri::command]
pub fn db_history_clear(app: AppHandle, host: Option<String>, file: Option<String>) -> Result<(), String> {
    let whose = whose(&app, host, file)?;
    app.state::<Hosts>().with_store(|s| s.forget_queries(&whose))
}
