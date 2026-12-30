//! PostgreSQL (SKEIN-68, docs/postgres/PROPOSAL.md §1 and §2), with tokio-postgres over a stream
//! Skein opens itself:
//!
//! - **Through an ssh host** (D2): `ssh -W <server>:<port>` on Skein's own master for that host
//!   ([`crate::tunnels::Master`]), the protocol on its pipes. Stop needs a second connection, and
//!   on the master that is not a second login. No port is opened on this computer.
//! - **A socket file**: one here, or a server's own, brought here by
//!   [`crate::tunnels::Master::forward_socket`].
//! - **Directly**, over TCP.
//!
//! Reading: each statement is prepared first, so the server refuses two statements in one text and
//! names the types; then it runs in a `BEGIN READ ONLY` of its own. A query goes through a cursor,
//! read up to the limit and closed at once: no transaction stays open behind an idle tab. This
//! guards against mistakes, not intent: a function such as `pg_terminate_backend` still acts.
//!
//! Writing (P6): the same in a `BEGIN READ WRITE`, committed at once, or left open for the user to
//! commit when it changed something. The server is told to end the session itself when such a
//! transaction is left alone: Skein's own clock stops with the computer it runs on.

mod browse;

use super::export::{Cell, Format as Exported, Out, What};
use super::shape::Dialect;
use super::{first_word, of_transactions, off, place, About, Checked, Column, DbError, Protection, Refused, Rows, Way, Written};
use crate::tls;
use bytes::BytesMut;
use futures_util::StreamExt;
use rustls::pki_types::ServerName;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::{pin, Pin};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::net::{TcpStream, UnixStream};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio_postgres::config::SslMode;
use tokio_postgres::error::{ErrorPosition, Severity, SqlState};
use tokio_postgres::tls::{ChannelBinding, TlsConnect, TlsStream};
use tokio_postgres::types::{to_sql_checked, Format, IsNull, Kind, ToSql, Type};
use tokio_postgres::{Client, Config, SimpleQueryMessage, SimpleQueryRow, Statement};

const CONNECT_SECS: u64 = 15;
/// TLS, the login and the server's greeting.
const LOGIN_SECS: u64 = 30;
/// How long the server may take to act on a cancel request.
const CANCEL_SECS: u64 = 5;
/// Rows asked for at a time.
const BATCH: usize = 500;
const STDERR_KEEP: usize = 4096;

// ----- What to connect to -----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tls {
    /// Encrypted, with the certificate checked: the default for a direct connection.
    Require,
    /// Encrypted when the server offers it, its certificate not checked: the default through ssh,
    /// which encrypts already.
    Prefer,
    Off,
}

/// A PostgreSQL host's fields, as the store keeps them. The password is in the keychain (D8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawParams")]
pub struct PgParams {
    /// The server's name or address, as the ssh host sees it when there is one; or, starting with
    /// `/`, the folder of its Unix socket.
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub tls: Tls,
    /// The ssh host to go through; none: directly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// Whether its query history is kept (PROPOSAL.md §4).
    pub history: bool,
}

#[derive(Deserialize)]
struct RawParams {
    host: String,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    database: Option<String>,
    user: String,
    #[serde(default)]
    tls: Option<Tls>,
    #[serde(default)]
    via: Option<String>,
    #[serde(default)]
    history: Option<bool>,
}

impl TryFrom<RawParams> for PgParams {
    type Error = String;

    fn try_from(r: RawParams) -> Result<PgParams, String> {
        let via = r.via.filter(|v| !v.is_empty());
        let p = PgParams {
            port: r.port.unwrap_or(5432),
            // As psql: the database named as the user.
            database: r.database.filter(|d| !d.is_empty()).unwrap_or_else(|| r.user.clone()),
            tls: r.tls.unwrap_or(if via.is_some() { Tls::Prefer } else { Tls::Require }),
            host: r.host,
            user: r.user,
            via,
            history: r.history.unwrap_or(true),
        };
        p.check()?;
        Ok(p)
    }
}

impl PgParams {
    pub fn check(&self) -> Result<(), String> {
        let socket = self.host.starts_with('/');
        // A link here may hold a password: it is not repeated.
        if !socket && self.host.contains(['/', '@']) {
            return Err("the server is a name or an address, not a link".into());
        }
        if self.host.is_empty() || self.host.starts_with('-') || self.host.chars().any(|c| c.is_control() || (!socket && c.is_whitespace())) {
            return Err(format!("{:?} is not a server", self.host));
        }
        if self.port == 0 {
            return Err("0 is not a port".into());
        }
        for (what, v) in [("user name", &self.user), ("database", &self.database)] {
            if v.is_empty() || v.chars().any(char::is_control) {
                return Err(format!("{v:?} is not a {what}"));
            }
        }
        Ok(())
    }

    /// The server's Unix socket, when `host` is a folder.
    pub fn socket(&self) -> Option<String> {
        self.host.starts_with('/').then(|| format!("{}/.s.PGSQL.{}", self.host.trim_end_matches('/'), self.port))
    }
}

/// How the bytes get to the server.
#[derive(Clone, Debug)]
pub enum Route {
    Direct,
    /// Over Skein's own connection to an ssh host: its name and the master's control socket.
    Ssh { host: String, sock: PathBuf },
    /// A socket file on this computer.
    Socket(PathBuf),
}

/// `ssh -W` over the master at `sock`. Without the master, ssh would try a connection of its own,
/// with none of the user's config: the proxy command that fails stops that.
fn pipe_args(host: &str, sock: &std::path::Path, server: &str, port: u16) -> Result<Vec<String>, String> {
    if host.is_empty() || host.starts_with('-') || host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("{host:?} is not a host"));
    }
    let server = if server.contains(':') && !server.starts_with('[') { format!("[{server}]") } else { server.to_string() };
    let mut a: Vec<String> = ["-F", "/dev/null", "-S"].map(String::from).to_vec();
    a.push(sock.display().to_string());
    for o in ["ControlMaster=no", "BatchMode=yes", "ProxyCommand=false"] {
        a.extend(["-o".into(), o.into()]);
    }
    a.extend(["-W".into(), format!("{server}:{port}"), host.into()]);
    Ok(a)
}

// ----- The stream -----

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
type Wire = Box<dyn Io>;

/// `ssh -W`'s stdin and stdout as one stream; dropping it ends that ssh.
struct Pipe {
    _child: Child,
    out: ChildStdout,
    into: ChildStdin,
}

impl AsyncRead for Pipe {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.out).poll_read(cx, buf)
    }
}

impl AsyncWrite for Pipe {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.into).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.into).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.into).poll_shutdown(cx)
    }
}

/// The last of what ssh said, for a connection that fails or ends.
type Said = Arc<Mutex<String>>;

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

async fn open(p: &PgParams, route: &Route, said: &Said) -> Result<Wire, String> {
    let wait = Duration::from_secs(CONNECT_SECS);
    let late = |what: &str| format!("{what}: no answer in {CONNECT_SECS} s");
    match route {
        Route::Direct => {
            let name = format!("{}:{}", p.host, p.port);
            let t = tokio::time::timeout(wait, TcpStream::connect((p.host.as_str(), p.port))).await.map_err(|_| late(&name))?.map_err(|e| format!("{name}: {e}"))?;
            let _ = t.set_nodelay(true);
            Ok(Box::new(t))
        }
        Route::Socket(path) => {
            let name = path.display().to_string();
            let s = tokio::time::timeout(wait, UnixStream::connect(path)).await.map_err(|_| late(&name))?.map_err(|e| format!("{name}: {e}"))?;
            Ok(Box::new(s))
        }
        Route::Ssh { host, sock } => {
            if !sock.exists() {
                return Err(format!("the ssh connection to {host} is not up"));
            }
            let mut child = Command::new("ssh")
                .args(pipe_args(host, sock, &p.host, p.port)?)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .map_err(|e| format!("ssh: {e}"))?;
            let (Some(into), Some(out), Some(mut err)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
                return Err("ssh: no pipes".into());
            };
            let said = said.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                while let Ok(n) = err.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    let mut s = locked(&said);
                    if s.len() < STDERR_KEEP {
                        s.push_str(&String::from_utf8_lossy(&buf[..n]));
                    }
                }
            });
            Ok(Box::new(Pipe { _child: child, out, into }))
        }
    }
}

// ----- TLS -----

/// TLS over the stream, once the server has agreed to it. SCRAM's channel binding is not offered:
/// the certificate check already ties the login to this server.
struct Connector {
    tls: tokio_rustls::TlsConnector,
    name: ServerName<'static>,
    used: Arc<AtomicBool>,
}

struct TlsWire<S>(tokio_rustls::client::TlsStream<S>);
struct Handshake<S>(tokio_rustls::Connect<S>);

impl<S: AsyncRead + AsyncWrite + Unpin> Future for Handshake<S> {
    type Output = io::Result<TlsWire<S>>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx).map_ok(TlsWire)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> TlsConnect<S> for Connector {
    type Stream = TlsWire<S>;
    type Error = io::Error;
    type Future = Handshake<S>;

    fn connect(self, stream: S) -> Handshake<S> {
        self.used.store(true, Ordering::Relaxed);
        Handshake(self.tls.connect(self.name, stream))
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncRead for TlsWire<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncWrite for TlsWire<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> TlsStream for TlsWire<S> {
    fn channel_binding(&self) -> ChannelBinding {
        ChannelBinding::none()
    }
}

/// How the connection to the server itself is protected (ssh, when there is one, comes on top).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Encryption {
    None,
    /// TLS, with a certificate nobody checked.
    Unchecked,
    Checked,
}

// ----- A value -----

/// A value sent as text, for the server to read as whatever type it wants there.
#[derive(Debug)]
struct Text<'a>(Option<&'a str>);

impl ToSql for Text<'_> {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Box<dyn std::error::Error + Sync + Send>> {
        match self.0 {
            Some(s) => {
                out.extend_from_slice(s.as_bytes());
                Ok(IsNull::No)
            }
            None => Ok(IsNull::Yes),
        }
    }

    fn accepts(_: &Type) -> bool {
        true
    }

    fn encode_format(&self, _: &Type) -> Format {
        Format::Text
    }

    to_sql_checked!();
}

/// A type as people write it: an array is `text[]`, not the catalog's `_text`.
fn type_name(t: &Type) -> String {
    match t.kind() {
        Kind::Array(of) => format!("{}[]", of.name()),
        _ => t.name().to_string(),
    }
}

fn numeric(t: &Type) -> bool {
    [Type::INT2, Type::INT4, Type::INT8, Type::FLOAT4, Type::FLOAT8, Type::NUMERIC, Type::MONEY, Type::OID].contains(t)
}

/// How the way to the server is protected: ssh or a socket, then TLS or not.
fn protection(p: &PgParams, route: &Route, tls: Encryption) -> Protection {
    let say = |text: &str, detail: String, warn: bool| Protection { text: text.into(), detail, warn };
    let server = &p.host;
    match (route, tls) {
        (Route::Direct, Encryption::Checked) => say("TLS", "Encrypted, and the server's certificate was checked.".into(), false),
        (Route::Direct, Encryption::Unchecked) => say("TLS, certificate not checked", format!("Encrypted, but nobody checked that this server is {server}: another could stand in for it. Encryption set to Required checks it."), true),
        (Route::Direct, Encryption::None) => say("not encrypted", "The queries and their results travel in clear: anyone on the way can read them.".into(), true),
        (Route::Socket(_), _) if p.via.is_none() => say("on this computer", "Through a socket file on this computer.".into(), false),
        (Route::Socket(_), _) => say("encrypted by ssh", "ssh as far as the host, then the server's own socket file there.".into(), false),
        (Route::Ssh { host, .. }, Encryption::Checked) => say("encrypted by ssh and TLS", format!("ssh as far as {host}, then TLS to {server} with its certificate checked."), false),
        (Route::Ssh { host, .. }, Encryption::Unchecked) => say("encrypted by ssh, TLS certificate not checked", format!("ssh as far as {host}, then TLS to {server}; nobody checked its certificate."), false),
        (Route::Ssh { host, .. }, Encryption::None) if local(server) => say("encrypted by ssh", format!("ssh as far as {host}, where the server is."), false),
        (Route::Ssh { host, .. }, Encryption::None) => say(&format!("encrypted by ssh as far as {host}"), format!("ssh as far as {host}; from there to {server} it is not encrypted."), false),
    }
}

/// An address of the computer itself.
fn local(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok_and(|a| a.is_loopback())
}

fn columns(s: &Statement) -> Vec<Column> {
    s.columns().iter().map(|c| Column { name: c.name().into(), type_name: type_name(c.type_()), numeric: numeric(c.type_()) }).collect()
}

// ----- The connection -----

pub struct Postgres {
    client: Client,
    params: PgParams,
    route: Route,
    pin: Option<String>,
    version: String,
    encryption: Encryption,
    ended: Arc<Mutex<Option<String>>>,
    /// One statement at a time.
    turn: tokio::sync::Mutex<()>,
    running: AtomicBool,
    stopping: AtomicBool,
    /// Held while a cancel request is on its way. A statement waits for it before it gives up its
    /// turn: a request that arrived late would stop the next one.
    cancel: tokio::sync::Mutex<()>,
    /// A transaction may be open: the last statement was dropped half-way.
    unfinished: AtomicBool,
    /// The user lets this tab change things.
    unlocked: AtomicBool,
    /// The number of the change that waits to be committed; 0: none.
    waiting: AtomicU64,
}

/// What a statement read to its end said of itself.
struct Fetched {
    /// Rows that came.
    came: usize,
    /// The count in the server's last words: `UPDATE 3`.
    count: u64,
}

impl Postgres {
    /// Connects and logs in. `pin`: the fingerprint of the certificate the user trusted for this
    /// host, if any.
    pub async fn connect(params: &PgParams, route: Route, password: Option<&str>, pin: Option<&str>) -> Result<Postgres, DbError> {
        params.check().map_err(DbError::other)?;
        let said = Said::default();
        let refused = tls::Refused::default();
        let used = Arc::new(AtomicBool::new(false));
        let mode = ssl_mode(params, &route);
        let connector = connector(params, mode, pin, refused.clone(), used.clone()).await?;
        let mut config = Config::new();
        config.user(&params.user).dbname(&params.database).application_name("Kairo").ssl_mode(mode);
        if let Some(p) = password {
            config.password(p);
        }
        let wire = open(params, &route, &said).await.map_err(DbError::other)?;
        let login = tokio::time::timeout(Duration::from_secs(LOGIN_SECS), config.connect_raw(wire, connector)).await;
        let (client, connection) = match login {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => {
                if let Some(r) = tls::take(&refused) {
                    return Err(DbError::Certificate { fingerprint: r.fingerprint, reason: r.reason, changed: pin.is_some() });
                }
                return Err(login_error(&e, &ssh_words(&said).await));
            }
            Err(_) => return Err(DbError::other(format!("the server did not answer in {LOGIN_SECS} s"))),
        };
        let version = connection.parameter("server_version").unwrap_or("").to_string();
        let ended = Arc::new(Mutex::new(None));
        let ended2 = ended.clone();
        tokio::spawn(async move {
            let why = match connection.await {
                Ok(()) => "the connection was closed".to_string(),
                Err(e) => words(&e),
            };
            let ssh = ssh_words(&said).await;
            *locked(&ended2) = Some(if ssh.is_empty() { why } else { format!("{why} ({ssh})") });
        });
        let encryption = match (used.load(Ordering::Relaxed), mode) {
            (false, _) => Encryption::None,
            (true, SslMode::Require) => Encryption::Checked,
            (true, _) => Encryption::Unchecked,
        };
        Ok(Postgres {
            client,
            params: params.clone(),
            route,
            pin: pin.map(str::to_string),
            version,
            encryption,
            ended,
            turn: tokio::sync::Mutex::new(()),
            running: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            cancel: tokio::sync::Mutex::new(()),
            unfinished: AtomicBool::new(false),
            unlocked: AtomicBool::new(false),
            waiting: AtomicU64::new(0),
        })
    }

    /// The server's version as it says it: `18.7`.
    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn about(&self) -> About {
        About {
            // "18.7 (Debian 18.7-1)": the number is enough.
            server: format!("PostgreSQL {}", self.version.split(' ').next().unwrap_or("")).trim_end().into(),
            database: self.params.database.clone(),
            dialect: "postgres",
            via: self.params.via.clone(),
            route: self.params.via.as_ref().map_or_else(|| "direct".into(), |v| format!("through {v}")),
            protection: protection(&self.params, &self.route, self.encryption),
        }
    }

    pub fn encryption(&self) -> Encryption {
        self.encryption
    }

    /// Whether the connection has ended, and why.
    pub fn ended(&self) -> Option<String> {
        locked(&self.ended).clone()
    }

    /// Has the server read a statement without running it: its mistakes, the values it takes, its
    /// columns.
    pub async fn check(&self, sql: &str) -> Result<Checked, DbError> {
        let _turn = self.turn.lock().await;
        self.tidy().await?;
        let s = self.prepare(sql).await?;
        Ok(Checked { columns: columns(&s), values: s.params().iter().map(type_name).collect() })
    }

    /// Runs one statement in a read-only transaction and keeps at most `limit` rows. `values` are
    /// its `$1`, `$2`…, as text; None is NULL.
    pub async fn read(&self, sql: &str, values: &[Option<String>], limit: usize) -> Result<Rows, DbError> {
        let _turn = self.turn.lock().await;
        runnable(sql)?;
        self.tidy().await?;
        let started = Instant::now();
        let mut out = self.on_its_turn(self.read_in_transaction(sql, values, limit)).await;
        if let Ok(r) = &mut out {
            r.elapsed_ms = started.elapsed().as_millis() as u64;
        }
        self.close(out.is_ok()).await;
        out
    }

    /// Runs `what` as the statement that Stop stops. When it is over, no request to stop it is on
    /// its way any more.
    async fn on_its_turn<T>(&self, what: impl Future<Output = Result<T, DbError>>) -> Result<T, DbError> {
        self.stopping.store(false, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);
        self.unfinished.store(true, Ordering::SeqCst);
        let out = what.await;
        self.running.store(false, Ordering::SeqCst);
        drop(self.cancel.lock().await);
        out
    }

    /// Closes a read's transaction. A setting made by the statement (SET search_path) stays, as it
    /// would in psql.
    async fn close(&self, ok: bool) {
        if ok && self.client.batch_execute("COMMIT").await.is_ok() {
            self.unfinished.store(false, Ordering::SeqCst);
        } else if !self.client.is_closed() {
            let _ = self.tidy().await;
        }
    }

    // ----- Writing -----

    pub(super) async fn unlock(&self) -> Result<(), DbError> {
        self.unlocked.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub(super) async fn lock(&self) -> Result<(), DbError> {
        self.unlocked.store(false, Ordering::SeqCst);
        self.roll_back(None).await
    }

    fn waits(&self) -> bool {
        self.waiting.load(Ordering::SeqCst) != 0
    }

    /// Runs one statement that may change something, and keeps at most `limit` of its rows: the
    /// rest is read and dropped, since stopping it would undo what it did. `ticket`: the number the
    /// change gets if it waits.
    pub(super) async fn write(&self, sql: &str, values: &[Option<String>], limit: usize, way: &Way, ticket: u64) -> Result<Written, DbError> {
        let _turn = self.turn.lock().await;
        if !self.unlocked.load(Ordering::SeqCst) {
            return Err(DbError::locked());
        }
        runnable(sql)?;
        self.tidy().await?;
        let started = Instant::now();
        let prepared = format!("skein_write_{ticket}");
        let ran = if way.outside {
            self.on_its_turn(self.by_itself(sql, values, limit)).await
        } else {
            self.on_its_turn(self.write_in_transaction(sql, values, limit, way, &prepared)).await
        };
        let ran = match ran {
            // Skein's word came after the statement's end, and before anything was kept.
            Ok(_) if !way.outside && self.stopping.load(Ordering::SeqCst) => Err(DbError::Stopped),
            r => r,
        };
        let (mut out, wrote) = match ran {
            Ok(r) => r,
            Err(e) => {
                if !self.client.is_closed() {
                    let _ = self.tidy().await;
                    if !values.is_empty() {
                        // Most often there is none: it is made and dropped in one transaction.
                        let _ = self.client.batch_execute(&format!("DEALLOCATE {prepared}")).await;
                    }
                }
                return Err(match e {
                    DbError::Ended { message } if way.outside => DbError::Unknown { message },
                    DbError::Statement(r) if way.outside || !values.is_empty() => DbError::Statement(Box::new(Refused { outside: false, ..*r })),
                    e => e,
                });
            }
        };
        out.rows.elapsed_ms = started.elapsed().as_millis() as u64;
        if way.outside {
            self.unfinished.store(false, Ordering::SeqCst);
        } else if wrote && way.wait.is_some() {
            self.unfinished.store(false, Ordering::SeqCst);
            self.waiting.store(ticket, Ordering::SeqCst);
            out.waits_ms = Some(0);
        } else {
            self.send_commit(wrote).await?;
        }
        Ok(out)
    }

    /// Commits the change that waits.
    pub(super) async fn commit(&self) -> Result<(), DbError> {
        let _turn = self.turn.lock().await;
        if let Some(message) = self.ended() {
            return Err(DbError::Ended { message });
        }
        if self.waiting.swap(0, Ordering::SeqCst) == 0 {
            return Err(DbError::nothing_waits());
        }
        self.unfinished.store(true, Ordering::SeqCst);
        self.send_commit(true).await
    }

    /// Rolls back the change that waits, or only the one with that number.
    pub(super) async fn roll_back(&self, ticket: Option<u64>) -> Result<(), DbError> {
        let _turn = self.turn.lock().await;
        let waiting = self.waiting.load(Ordering::SeqCst);
        if waiting == 0 || ticket.is_some_and(|t| t != waiting) {
            return Ok(());
        }
        self.waiting.store(0, Ordering::SeqCst);
        self.unfinished.store(true, Ordering::SeqCst);
        self.tidy().await
    }

    /// Commits the open transaction. When the connection goes before the answer comes, the server
    /// may have done it or not. `wrote`: there is something to lose.
    async fn send_commit(&self, wrote: bool) -> Result<(), DbError> {
        let Err(e) = self.client.batch_execute("COMMIT").await else {
            self.unfinished.store(false, Ordering::SeqCst);
            return Ok(());
        };
        match self.error(e, "", 0).await {
            DbError::Ended { message } if wrote => Err(DbError::Unknown { message }),
            e @ DbError::Ended { .. } => Err(e),
            // Refused (a constraint checked only now): the server has rolled back.
            e => {
                let _ = self.tidy().await;
                Err(e)
            }
        }
    }

    /// The statement, and whether it changed anything: that is what a transaction with a number
    /// of its own has done.
    async fn write_in_transaction(&self, sql: &str, values: &[Option<String>], limit: usize, way: &Way, prepared: &str) -> Result<(Written, bool), DbError> {
        // A little longer than Skein's own clock, which rolls back without losing the connection.
        let alone = way.wait.unwrap_or(Duration::from_secs(60)) + Duration::from_secs(10);
        let begin = format!("BEGIN READ WRITE; SET LOCAL idle_in_transaction_session_timeout = {}", alone.as_millis());
        self.step(&begin).await?;
        let s = self.prepare_for(sql, values).await?;
        let mut out = Written { rows: Rows { columns: columns(&s), ..Rows::default() }, ..Written::default() };
        if is_query(sql, &s) {
            match self.declare(sql, &s, values).await {
                // Nothing has run yet: only its cursor was refused.
                Err(e) if no_cursor(&e) => {
                    self.step("ROLLBACK").await?;
                    self.step(&begin).await?;
                }
                Err(e) => return Err(e),
                Ok(()) => {
                    self.through_cursor(limit, &mut out.rows).await?;
                    let wrote = self.wrote().await?;
                    if wrote && out.rows.more {
                        // Its functions change things, and the rows not read are theirs too.
                        self.step("MOVE FORWARD ALL FROM skein_read").await?;
                    }
                    return Ok((out, wrote));
                }
            }
        }
        let mut held = 0;
        let rows = &mut out.rows;
        let fetched = if values.is_empty() {
            self.fetch(sql, sql, &mut |r| keep(rows, &mut held, limit, r)).await?
        } else {
            let run = self.with_values(sql, &s, values, prepared).await?;
            let f = self.fetch(&run, "", &mut |r| keep(rows, &mut held, limit, r)).await?;
            self.step(&format!("DEALLOCATE {prepared}")).await?;
            f
        };
        out.changed = match first_word(sql).as_str() {
            "insert" | "update" | "delete" | "merge" => Some(fetched.count),
            // With columns the count may be of the rows it shows.
            "with" if out.rows.columns.is_empty() => Some(fetched.count),
            _ => None,
        };
        let wrote = self.wrote().await?;
        Ok((out, wrote))
    }

    /// Runs a statement by itself, for what cannot be in a transaction. Prepared first, as always:
    /// two statements in one text would run in one.
    async fn by_itself(&self, sql: &str, values: &[Option<String>], limit: usize) -> Result<(Written, bool), DbError> {
        if !values.is_empty() {
            return Err(DbError::other("a statement that runs outside a transaction takes no values"));
        }
        self.not_stopped()?;
        let s = self.prepare(sql).await?;
        let mut out = Written { rows: Rows { columns: columns(&s), ..Rows::default() }, ..Written::default() };
        let (rows, mut held) = (&mut out.rows, 0);
        self.fetch(sql, sql, &mut |r| keep(rows, &mut held, limit, r)).await?;
        Ok((out, true))
    }

    /// Makes `sql` ready with its values and returns what runs it. The rows are wanted as text,
    /// which only the simple protocol gives, and that one takes no values: so they are sent apart,
    /// into settings of this transaction, and the statement reads them from there.
    async fn with_values(&self, sql: &str, s: &Statement, values: &[Option<String>], prepared: &str) -> Result<String, DbError> {
        if !matches!(first_word(sql).as_str(), "insert" | "update" | "delete" | "merge" | "select" | "values" | "with" | "table") {
            return Err(DbError::other("values work in SELECT, VALUES, TABLE, WITH, INSERT, UPDATE, DELETE and MERGE only"));
        }
        let ident = |n: &str| format!("\"{}\"", n.replace('"', "\"\""));
        let mut given = Vec::new();
        for (i, (v, t)) in values.iter().zip(s.params()).enumerate() {
            let Some(v) = v else {
                given.push("NULL".to_string());
                continue;
            };
            self.not_stopped()?;
            let name = format!("skein.v{}", i + 1);
            if let Err(e) = self.client.query_typed("select pg_catalog.set_config($1, $2, true)", &[(&name.as_str(), Type::TEXT), (&v.as_str(), Type::TEXT)]).await {
                return Err(self.error(e, "", 0).await);
            }
            given.push(format!("pg_catalog.current_setting('{name}')::{}.{}", ident(t.schema()), ident(t.name())));
        }
        self.not_stopped()?;
        let head = format!("PREPARE {prepared} AS ");
        if let Err(e) = self.client.batch_execute(&format!("{head}{sql}")).await {
            return Err(self.error(e, sql, head.len()).await);
        }
        Ok(format!("EXECUTE {prepared} ({})", given.join(", ")))
    }

    /// Whether the open transaction has changed anything (or locked rows, which matters as much).
    async fn wrote(&self) -> Result<bool, DbError> {
        match self.client.simple_query("select pg_catalog.txid_current_if_assigned() is not null").await {
            Ok(m) => Ok(m.iter().any(|m| matches!(m, SimpleQueryMessage::Row(r) if r.get(0) == Some("t")))),
            Err(e) => Err(self.error(e, "", 0).await),
        }
    }

    // ----- Export -----

    pub(super) async fn export(&self, what: &What, format: Exported, to: &Path, count: Arc<AtomicU64>) -> Result<u64, DbError> {
        let (sql, values) = match what {
            What::Query { sql, values, shape } => (shape.around(sql, Dialect::Postgres, None)?, values.clone()),
            What::Table(ask) => (self.all_rows(ask).await?, vec![]),
        };
        let _turn = self.turn.lock().await;
        runnable(&sql)?;
        self.tidy().await?;
        let to = to.to_path_buf();
        let out = off(move || Out::new(format, &to, count)).await?;
        let out = self.on_its_turn(self.export_in_transaction(&sql, &values, out)).await;
        self.close(out.is_ok()).await;
        // Stopped after the last row was read: the file is not wanted any more.
        let out = out.and_then(|o| self.not_stopped().map(|()| o)).map_err(|e| what.error(e))?;
        off(move || out.finish()).await
    }

    async fn export_in_transaction(&self, sql: &str, values: &[Option<String>], mut out: Out) -> Result<Out, DbError> {
        /// What a batch of rows should come to, about: they are held in memory.
        const BYTES: usize = 4 * 1024 * 1024;
        self.step("BEGIN READ ONLY").await?;
        let s = self.prepare_for(sql, values).await?;
        let columns = columns(&s);
        if columns.is_empty() {
            return Err(DbError::other("this statement gives no rows to export"));
        }
        let kinds: Vec<Shape> = s.columns().iter().map(|c| Shape::of(c.type_())).collect();
        out.columns(&columns);
        if !is_query(sql, &s) {
            if !values.is_empty() {
                return Err(only_queries());
            }
            self.fetch(sql, sql, &mut |r| send(&mut out, &kinds, r)).await?;
            return Ok(out);
        }
        self.declare(sql, &s, values).await?;
        let mut ask = 100;
        loop {
            let mut bytes = 0;
            let next = format!("FETCH FORWARD {ask} FROM skein_read");
            let mut each = |r: &SimpleQueryRow| {
                bytes += (0..r.len()).map(|i| value(r, i).map_or(0, str::len)).sum::<usize>();
                send(&mut out, &kinds, r);
            };
            let came = self.fetch(&next, "", &mut each).await?.came;
            out = off(move || out.flush().map(|()| out)).await?;
            if came < ask {
                return Ok(out);
            }
            ask = (BYTES / (bytes / came).max(1)).clamp(1, 2000);
        }
    }

    /// Stops the statement that is running, if one is. What it did first, end or stop, is what
    /// [`Postgres::read`] answers.
    pub async fn stop(&self) -> Result<(), DbError> {
        let _cancel = self.cancel.lock().await;
        if !self.running.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.stopping.store(true, Ordering::SeqCst);
        self.send_cancel().await
    }

    /// Has the server cancel what this connection runs, on a connection of its own.
    async fn send_cancel(&self) -> Result<(), DbError> {
        let mode = ssl_mode(&self.params, &self.route);
        let connector = connector(&self.params, mode, self.pin.as_deref(), tls::Refused::default(), Arc::default()).await?;
        let mut wire = open(&self.params, &self.route, &Said::default()).await.map_err(DbError::other)?;
        let sent = async {
            match self.client.cancel_token().cancel_query_raw(&mut wire, connector).await {
                // The server closes as soon as it has the request, at times before TLS has said its
                // goodbye: that goodbye finds nobody, and the request is there.
                Err(e) if gone(&e) => return Ok(()),
                r => r.map_err(|e| DbError::other(words(&e)))?,
            }
            // The server closes this connection once it has passed the request on.
            let mut rest = [0u8; 256];
            while matches!(wire.read(&mut rest).await, Ok(n) if n > 0) {}
            Ok(())
        };
        tokio::time::timeout(Duration::from_secs(CANCEL_SECS), sent).await.map_err(|_| DbError::other("the server did not answer the stop request"))?
    }

    // ----- One statement -----

    /// Ends a transaction left open by a statement that was dropped or failed. Not one that waits
    /// for the user: nothing else can run then.
    async fn tidy(&self) -> Result<(), DbError> {
        if self.waits() {
            return Err(match self.ended() {
                Some(message) => DbError::Ended { message },
                None => DbError::a_change_waits(),
            });
        }
        if self.unfinished.load(Ordering::SeqCst) {
            if let Err(e) = self.client.batch_execute("ROLLBACK").await {
                return Err(self.error(e, "", 0).await);
            }
            self.unfinished.store(false, Ordering::SeqCst);
        }
        Ok(())
    }

    async fn prepare(&self, sql: &str) -> Result<Statement, DbError> {
        match self.client.prepare(sql).await {
            Ok(s) => Ok(s),
            Err(e) => Err(self.error(e, sql, 0).await),
        }
    }

    /// A step's own text (no `sql` of the user's in it).
    async fn step(&self, text: &str) -> Result<(), DbError> {
        self.not_stopped()?;
        match self.client.batch_execute(text).await {
            Ok(()) => Ok(()),
            Err(e) => Err(self.error(e, "", 0).await),
        }
    }

    /// Stopped between two steps, when the server had nothing to cancel.
    fn not_stopped(&self) -> Result<(), DbError> {
        if self.stopping.load(Ordering::SeqCst) {
            return Err(DbError::Stopped);
        }
        Ok(())
    }

    /// Prepares a statement that is about to run with `values`.
    async fn prepare_for(&self, sql: &str, values: &[Option<String>]) -> Result<Statement, DbError> {
        let s = self.prepare(sql).await?;
        if s.params().len() != values.len() {
            return Err(DbError::other(format!("the statement takes {} values, not {}", s.params().len(), values.len())));
        }
        Ok(s)
    }

    async fn read_in_transaction(&self, sql: &str, values: &[Option<String>], limit: usize) -> Result<Rows, DbError> {
        self.step("BEGIN READ ONLY").await?;
        let s = self.prepare_for(sql, values).await?;
        let mut out = Rows { columns: columns(&s), ..Rows::default() };
        if is_query(sql, &s) {
            match self.declare(sql, &s, values).await {
                // Run as it is, for the server's own answer.
                Err(e) if values.is_empty() && no_cursor(&e) => {
                    self.step("ROLLBACK").await?;
                    self.step("BEGIN READ ONLY").await?;
                }
                Err(e) => return Err(e),
                Ok(()) => {
                    self.through_cursor(limit, &mut out).await?;
                    return Ok(out);
                }
            }
        }
        if !values.is_empty() {
            return Err(only_queries());
        }
        let mut held = 0;
        self.fetch(sql, sql, &mut |r| keep(&mut out, &mut held, limit, r)).await?;
        Ok(out)
    }

    /// Opens the cursor `skein_read` for a query.
    async fn declare(&self, sql: &str, s: &Statement, values: &[Option<String>]) -> Result<(), DbError> {
        const DECLARE: &str = "DECLARE skein_read NO SCROLL CURSOR FOR ";
        self.not_stopped()?;
        let values: Vec<Text<'_>> = values.iter().map(|v| Text(v.as_deref())).collect();
        let values: Vec<&(dyn ToSql + Sync)> = values.iter().map(|v| v as &(dyn ToSql + Sync)).collect();
        let declared = async {
            let d = self.client.prepare_typed(&format!("{DECLARE}{sql}"), s.params()).await?;
            self.client.execute(&d, &values).await
        };
        match declared.await {
            Ok(_) => Ok(()),
            Err(e) => Err(self.error(e, sql, DECLARE.len()).await),
        }
    }

    async fn through_cursor(&self, limit: usize, out: &mut Rows) -> Result<(), DbError> {
        let mut held = 0;
        while !out.more {
            // One more than the limit, to know whether there was more.
            let ask = BATCH.min(limit - out.rows.len() + 1);
            let next = format!("FETCH FORWARD {ask} FROM skein_read");
            if self.fetch(&next, "", &mut |r| keep(out, &mut held, limit, r)).await?.came < ask {
                break;
            }
        }
        Ok(())
    }

    /// Runs `text` to its end, and gives each of its rows to `each`. `sql`: the user's statement
    /// when `text` is it, for an error's place.
    async fn fetch(&self, text: &str, sql: &str, each: &mut (dyn FnMut(&SimpleQueryRow) + Send)) -> Result<Fetched, DbError> {
        self.not_stopped()?;
        let stream = match self.client.simple_query_raw(text).await {
            Ok(s) => s,
            Err(e) => return Err(self.error(e, sql, 0).await),
        };
        let mut stream = pin!(stream);
        let mut out = Fetched { came: 0, count: 0 };
        while let Some(m) = stream.next().await {
            match m {
                Ok(SimpleQueryMessage::Row(r)) => {
                    out.came += 1;
                    each(&r);
                }
                Ok(SimpleQueryMessage::CommandComplete(n)) => out.count = n,
                Ok(_) => {}
                Err(e) => return Err(self.error(e, sql, 0).await),
            }
        }
        Ok(out)
    }

    /// An error of the library in Skein's terms. `prefix`: the characters Skein put before `sql`.
    async fn error(&self, e: tokio_postgres::Error, sql: &str, prefix: usize) -> DbError {
        // The server's last words, just before it closes the connection.
        let last = e.as_db_error().is_some_and(|d| matches!(d.parsed_severity(), Some(Severity::Fatal | Severity::Panic)));
        if last || self.client.is_closed() || e.is_closed() {
            // The connection's own task knows why; it may be a moment behind.
            for _ in 0..20 {
                if let Some(message) = self.ended() {
                    return DbError::Ended { message: if last { words(&e) } else { message } };
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            return DbError::Ended { message: words(&e) };
        }
        let Some(d) = e.as_db_error() else { return DbError::other(words(&e)) };
        if d.code() == &SqlState::QUERY_CANCELED && self.stopping.load(Ordering::SeqCst) {
            return DbError::Stopped;
        }
        let place = match d.position() {
            Some(ErrorPosition::Original(at)) if !sql.is_empty() => (*at as usize).checked_sub(prefix).filter(|at| *at > 0).map(|at| place(sql, at)),
            _ => None,
        };
        DbError::Statement(Box::new(Refused {
            message: d.message().into(),
            detail: d.detail().map(Into::into),
            hint: d.hint().map(Into::into),
            system: "SQLSTATE",
            code: d.code().code().into(),
            place,
            writes: d.code() == &SqlState::READ_ONLY_SQL_TRANSACTION,
            // "VACUUM cannot run inside a transaction block"; a procedure that commits by itself.
            outside: [SqlState::ACTIVE_SQL_TRANSACTION, SqlState::INVALID_TRANSACTION_TERMINATION].contains(d.code()),
        }))
    }
}

/// Refuses what is never run as a statement of the user's.
fn runnable(sql: &str) -> Result<(), DbError> {
    match first_word(sql).as_str() {
        "" => Err(DbError::other("there is no statement here")),
        w if of_transactions(w) => Err(DbError::other("Kairo opens and closes the transaction itself")),
        // Its data would come or go outside the result; and COPY … FROM STDIN would wait for ever.
        "copy" => Err(DbError::other("COPY cannot run here")),
        _ => Ok(()),
    }
}

/// A statement that a cursor can read.
fn is_query(sql: &str, s: &Statement) -> bool {
    matches!(first_word(sql).as_str(), "select" | "values" | "with" | "table") && !s.columns().is_empty()
}

/// What a cursor cannot hold after all: a WITH that writes, SELECT INTO.
fn no_cursor(e: &DbError) -> bool {
    matches!(e, DbError::Statement(r) if ["0A000", "42P11"].contains(&r.code.as_str()))
}

fn only_queries() -> DbError {
    DbError::other("values work in SELECT, VALUES, TABLE and WITH queries only while reading")
}

/// A database that says SQL_ASCII may hold bytes that are no text.
fn value(r: &SimpleQueryRow, i: usize) -> Option<&str> {
    r.try_get(i).unwrap_or(Some("\u{fffd}"))
}

fn keep(out: &mut Rows, held: &mut usize, limit: usize, r: &SimpleQueryRow) {
    out.keep(held, limit, (0..r.len()).map(|i| value(r, i)));
}

/// How a column's values are written in a file that has types (JSON).
#[derive(Clone, Copy)]
enum Shape {
    Text,
    Bare,
    Bool,
}

impl Shape {
    fn of(t: &Type) -> Shape {
        match *t {
            Type::BOOL => Shape::Bool,
            Type::JSON | Type::JSONB => Shape::Bare,
            // Money comes with its sign, and is text.
            _ if numeric(t) && *t != Type::MONEY => Shape::Bare,
            _ => Shape::Text,
        }
    }
}

fn send(out: &mut Out, kinds: &[Shape], r: &SimpleQueryRow) {
    let cells: Vec<Cell<'_>> = (0..r.len())
        .map(|i| match (value(r, i), kinds.get(i)) {
            (None, _) => Cell::Null,
            (Some(v), Some(Shape::Bare)) => Cell::Bare(v),
            (Some(v), Some(Shape::Bool)) => Cell::Bool(v == "t", v),
            (Some(v), _) => Cell::Text(v),
        })
        .collect();
    out.row(&cells);
}

/// A Unix socket has no TLS in PostgreSQL.
fn ssl_mode(p: &PgParams, route: &Route) -> SslMode {
    match (route, p.tls) {
        (Route::Socket(_), _) | (_, Tls::Off) => SslMode::Disable,
        (_, Tls::Prefer) => SslMode::Prefer,
        (_, Tls::Require) => SslMode::Require,
    }
}

async fn connector(p: &PgParams, mode: SslMode, pin: Option<&str>, refused: tls::Refused, used: Arc<AtomicBool>) -> Result<Connector, DbError> {
    let config = match mode {
        SslMode::Require => tls::checked(pin, refused).await,
        _ => tls::unchecked(),
    }
    .map_err(DbError::other)?;
    let name = match ServerName::try_from(p.host.clone()) {
        Ok(n) => n,
        // Never used: no TLS on a socket, and no check of the name without Require.
        Err(_) if mode != SslMode::Require => ServerName::IpAddress(std::net::Ipv4Addr::LOCALHOST.into()),
        Err(_) => return Err(DbError::other(format!("{:?} is not a name a certificate can carry", p.host))),
    };
    Ok(Connector { tls: tokio_rustls::TlsConnector::from(config), name, used })
}

fn login_error(e: &tokio_postgres::Error, ssh: &str) -> DbError {
    let message = words(e);
    if e.code() == Some(&SqlState::INVALID_PASSWORD) || (e.as_db_error().is_none() && message.contains("password missing")) {
        return DbError::Login { message };
    }
    if e.as_db_error().is_none() && message.ends_with("server does not support TLS") {
        return DbError::other("the server offers no encryption (TLS), and this host requires it");
    }
    // ssh knows why nothing came back (the server's port refused, the master gone).
    DbError::other(if ssh.is_empty() || e.as_db_error().is_some() { message } else { ssh.to_string() })
}

/// The other end closed while something was written to it.
fn gone(e: &tokio_postgres::Error) -> bool {
    let cause = std::error::Error::source(e).and_then(|s| s.downcast_ref::<io::Error>());
    cause.is_some_and(|e| matches!(e.kind(), io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset))
}

/// The library's error with what caused it: its own text leaves the server's words out.
fn words(e: &tokio_postgres::Error) -> String {
    if let Some(d) = e.as_db_error() {
        return d.message().to_string();
    }
    match std::error::Error::source(e) {
        Some(s) => format!("{e}: {s}"),
        None => e.to_string(),
    }
}

/// ssh's last line, which may come just after the stream closed.
async fn ssh_words(said: &Said) -> String {
    for _ in 0..8 {
        let l = last_line(&locked(said));
        if !l.is_empty() {
            return l;
        }
        // Only an ssh route has anyone else holding it, to write in it.
        if Arc::strong_count(said) < 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    String::new()
}

fn last_line(text: &str) -> String {
    text.lines().map(str::trim).rev().find(|l| !l.is_empty()).unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(json: &str) -> Result<PgParams, String> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }

    #[test]
    fn params_take_defaults() {
        let p = params(r#"{"host":"192.0.2.40","user":"app"}"#).unwrap();
        assert_eq!((p.port, p.database.as_str(), p.tls, p.socket()), (5432, "app", Tls::Require, None));
        let p = params(r#"{"host":"192.0.2.40","user":"app","database":"shop","via":"bastion"}"#).unwrap();
        assert_eq!((p.database.as_str(), p.tls, p.via.as_deref()), ("shop", Tls::Prefer, Some("bastion")));
        let p = params(r#"{"host":"/var/run/postgresql/","user":"app","port":5433}"#).unwrap();
        assert_eq!(p.socket().as_deref(), Some("/var/run/postgresql/.s.PGSQL.5433"));
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(serde_json::from_value::<PgParams>(v).unwrap(), p);
        for bad in [r#"{"host":"","user":"a"}"#, r#"{"host":"a b","user":"a"}"#, r#"{"host":"-W","user":"a"}"#, r#"{"host":"h","user":""}"#, r#"{"host":"h","user":"a","port":0}"#, r#"{"host":"h","user":"a","tls":"maybe"}"#] {
            assert!(params(bad).is_err(), "{bad}");
        }
        // A link put where the server goes: it is no server, and its password is not said.
        for link in ["postgres://app:hunter2@db/shop", "app:hunter2@db", "db/shop?password=hunter2"] {
            let said = params(&serde_json::json!({ "host": link, "user": "a" }).to_string()).unwrap_err();
            assert!(said.contains("not a link") && !said.contains("hunter2"), "{said}");
        }
    }

    #[test]
    fn the_ssh_pipe() {
        let sock = std::path::Path::new("/tmp/s");
        let a = pipe_args("bastion", sock, "192.0.2.40", 5432).unwrap();
        assert_eq!(a[..4], ["-F", "/dev/null", "-S", "/tmp/s"]);
        assert_eq!(a[a.len() - 3..], ["-W", "192.0.2.40:5432", "bastion"]);
        assert!(a.contains(&"ProxyCommand=false".to_string()));
        assert!(pipe_args("bastion", sock, "2001:db8::1", 5432).unwrap().contains(&"[2001:db8::1]:5432".to_string()));
        assert!(pipe_args("-oProxyCommand=x", sock, "h", 1).is_err());
    }

    #[test]
    fn what_is_not_protected_or_not_checked_is_said() {
        let p = |json: &str| params(json).unwrap();
        let direct = p(r#"{"host":"db.example.net","user":"app"}"#);
        let of = |tls| protection(&direct, &Route::Direct, tls);
        assert!(!of(Encryption::Checked).warn);
        assert_eq!((of(Encryption::None).text.as_str(), of(Encryption::None).warn), ("not encrypted", true));
        assert_eq!((of(Encryption::Unchecked).text.as_str(), of(Encryption::Unchecked).warn), ("TLS, certificate not checked", true));
        let ssh = Route::Ssh { host: "bastion".into(), sock: "/tmp/s".into() };
        let far = p(r#"{"host":"192.0.2.40","user":"app","via":"bastion"}"#);
        assert_eq!(protection(&far, &ssh, Encryption::None).text, "encrypted by ssh as far as bastion");
        assert!(protection(&far, &ssh, Encryption::None).detail.contains("not encrypted"));
        assert!(protection(&far, &ssh, Encryption::Unchecked).text.contains("not checked"));
        for near in ["localhost", "127.0.0.1", "::1"] {
            let near = PgParams { host: near.into(), ..far.clone() };
            assert_eq!(protection(&near, &ssh, Encryption::None).text, "encrypted by ssh", "{}", near.host);
        }
    }

    #[test]
    fn types_as_people_write_them() {
        assert_eq!(type_name(&Type::INT8), "int8");
        assert_eq!(type_name(&Type::TEXT_ARRAY), "text[]");
        assert!(numeric(&Type::NUMERIC) && !numeric(&Type::TEXT) && !numeric(&Type::INT4_ARRAY));
    }
}
