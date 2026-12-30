//! A SQLite file on this computer in a query tab (SKEIN-68, docs/postgres/PROPOSAL.md §8, P5).
//!
//! - The file is opened read-only by SQLite itself, and never made when it is missing. The one
//!   statement that would still write, `VACUUM INTO` (a new file), is refused here.
//! - An unlocked tab (P6) has a second connection, which writes: what only reads (browsing, a direct
//!   run of a saved query, an export) still goes over the first and cannot change the file.
//! - SQLite works in the caller's thread: every question runs off the async workers, one at a time.
//! - No statement stays open once it is read, so the file is never held against its other programs.
//! - A SQLite value has its own type, whatever its column says; rows come as text, as `sqlite3`
//!   writes them, and a blob as `x'…'`.

mod browse;

use super::export::{Cell, Format, Out, What};
use super::held::{identity, is_own, Held, Identity};
use super::shape::Dialect;
use super::{first_word_flat as first_word, of_transactions, off, place, About, Checked, Column, DbError, Protection, Refused, Rows, Way, Written, MAX_VALUE};
use rusqlite::config::DbConfig;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, InterruptHandle, OpenFlags, Statement, TransactionState};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

/// How long a file locked by another program is waited for.
const BUSY: Duration = Duration::from_secs(5);

/// A SQLite host as saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "RawParams")]
pub struct SqliteParams {
    /// The file: a whole path, or one from `~`.
    pub file: String,
    /// Its query history is kept.
    pub history: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawParams {
    #[serde(default)]
    file: String,
    #[serde(default)]
    history: Option<bool>,
}

impl TryFrom<RawParams> for SqliteParams {
    type Error = String;
    fn try_from(r: RawParams) -> Result<SqliteParams, String> {
        let p = SqliteParams { file: r.file.trim().to_string(), history: r.history.unwrap_or(true) };
        if p.file.is_empty() {
            return Err("the file is needed".into());
        }
        if p.file.chars().any(char::is_control) {
            return Err("the file's path must be one line".into());
        }
        if !p.path().is_absolute() {
            return Err("the file needs its whole path, from / or ~".into());
        }
        Ok(p)
    }
}

impl SqliteParams {
    pub fn path(&self) -> PathBuf {
        crate::connect::expand(&self.file)
    }
}

/// What the statements run on: shared with the thread one of them is on.
struct Inner {
    path: PathBuf,
    identity: Identity,
    /// One question at a time: whoever writes holds this one too.
    conn: Mutex<Connection>,
    /// The connection that writes, while the tab is unlocked.
    writer: Mutex<Option<Connection>>,
    writer_interrupt: Mutex<Option<InterruptHandle>>,
    /// The number of the change that waits to be committed; 0: none.
    waiting: AtomicU64,
    stopping: AtomicBool,
    /// The files its statements attached. These two last, so they go after the connections.
    attached: Attached,
    _held: Held,
}

/// Held as the tab's own file is, until the tab closes.
type Attached = Arc<Mutex<Vec<Held>>>;

impl Inner {
    /// Another file at the path, or none: SQLite would go on reading the old one, and show what
    /// nobody writes to any more.
    fn ended(&self) -> Option<String> {
        match std::fs::metadata(&self.path) {
            Ok(m) if identity(&m) == self.identity => None,
            Ok(_) => Some(format!("{} was replaced by another file", self.path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(format!("{} is no longer there", self.path.display())),
            Err(e) => Some(format!("{}: {e}", self.path.display())),
        }
    }

    fn waits(&self) -> bool {
        self.waiting.load(Ordering::SeqCst) != 0
    }

    /// Whether a question can be asked now.
    fn free(&self) -> Result<(), DbError> {
        match self.ended() {
            Some(message) => Err(DbError::Ended { message }),
            None if self.waits() => Err(DbError::a_change_waits()),
            None => Ok(()),
        }
    }

    fn not_stopped(&self) -> Result<(), DbError> {
        if self.stopping.load(Ordering::SeqCst) {
            return Err(DbError::Stopped);
        }
        Ok(())
    }

    /// Runs `f` on the connection that writes, once nothing of this tab reads the file: a reader
    /// would hold up the commit.
    fn writing<T>(&self, f: impl FnOnce(&Connection) -> Result<T, DbError>) -> Result<T, DbError> {
        let _reader = locked(&self.conn);
        let writer = locked(&self.writer);
        f(writer.as_ref().ok_or_else(DbError::locked)?)
    }
}

/// Ends a transaction. SQLite may have ended it already, as after an INSERT that was stopped.
fn roll_back(w: &Connection) {
    if !w.is_autocommit() {
        let _ = w.execute_batch("ROLLBACK");
    }
}

pub struct Sqlite {
    inner: Arc<Inner>,
    interrupt: InterruptHandle,
}

impl Sqlite {
    pub async fn open(p: &SqliteParams) -> Result<Sqlite, DbError> {
        let path = p.path();
        off(move || Sqlite::open_now(path)).await
    }

    fn open_now(path: PathBuf) -> Result<Sqlite, DbError> {
        let shown = path.display();
        // Looked at by name only: opening and closing the file here would drop the locks SQLite
        // holds on it for another tab (POSIX locks belong to the whole program).
        let m = std::fs::metadata(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => DbError::other(format!("there is no file {shown}")),
            _ => DbError::other(format!("{shown}: {e}")),
        })?;
        if !m.is_file() {
            return Err(DbError::other(format!("{shown} is not a file")));
        }
        let held = Held::new(identity(&m));
        let attached = Attached::default();
        let conn = connection(&path, OpenFlags::SQLITE_OPEN_READ_ONLY, &attached)?;
        let interrupt = conn.get_interrupt_handle();
        let inner = Inner {
            identity: identity(&m),
            path,
            conn: Mutex::new(conn),
            writer: Mutex::default(),
            writer_interrupt: Mutex::default(),
            waiting: AtomicU64::new(0),
            stopping: AtomicBool::new(false),
            attached,
            _held: held,
        };
        Ok(Sqlite { inner: Arc::new(inner), interrupt })
    }

    pub fn about(&self) -> About {
        About {
            server: format!("SQLite {}", rusqlite::version()),
            database: self.inner.path.file_name().map_or_else(|| self.inner.path.display().to_string(), |n| n.to_string_lossy().into_owned()),
            dialect: "sqlite",
            via: None,
            route: "a file on this computer".into(),
            protection: Protection { text: String::new(), detail: self.inner.path.display().to_string(), warn: false },
        }
    }

    pub fn ended(&self) -> Option<String> {
        self.inner.ended()
    }

    /// Has SQLite read a statement without running it. A PRAGMA is not read: some act already then.
    pub async fn check(&self, sql: &str) -> Result<Checked, DbError> {
        if first_word(sql) == "pragma" {
            return Ok(Checked { columns: vec![], values: vec![] });
        }
        let sql = sql.to_string();
        self.on(move |c| {
            let s = prepare(c, &sql)?;
            let columns = s.columns().map(|c| column(c.name(), c.decl_type())).collect();
            // SQLite takes any type anywhere: there is none to say.
            Ok(Checked { columns, values: vec![String::new(); s.parameter_count()] })
        })
        .await
    }

    pub async fn read(&self, sql: &str, values: &[Option<String>], limit: usize) -> Result<Rows, DbError> {
        runnable(sql, true)?;
        let (sql, values) = (sql.to_string(), values.to_vec());
        self.on(move |c| Ok(rows(c, &sql, &values, 0, limit)?.0)).await
    }

    /// Stops the statement that is running; without one it does nothing.
    pub fn stop(&self) {
        self.inner.stopping.store(true, Ordering::SeqCst);
        self.interrupt.interrupt();
        if let Some(i) = &*locked(&self.inner.writer_interrupt) {
            i.interrupt();
        }
    }

    // ----- Writing -----

    pub(super) async fn unlock(&self) -> Result<(), DbError> {
        let inner = self.inner.clone();
        off(move || {
            let _reader = locked(&inner.conn);
            let mut writer = locked(&inner.writer);
            if writer.is_some() {
                return Ok(());
            }
            inner.free()?;
            let shown = inner.path.display();
            if is_own(&inner.path) {
                return Err(DbError::other(format!("{shown} is Kairo's own: it can only be read")));
            }
            let w = connection(&inner.path, OpenFlags::SQLITE_OPEN_READ_WRITE, &inner.attached)?;
            // SQLite opens a file one may not write as if only reading had been asked for.
            if w.is_readonly("main").map_err(DbError::other)? {
                return Err(DbError::other(format!("{shown} cannot be changed: you may not write to it")));
            }
            inner.free()?;
            *locked(&inner.writer_interrupt) = Some(w.get_interrupt_handle());
            *writer = Some(w);
            Ok(())
        })
        .await
    }

    pub(super) async fn lock(&self) -> Result<(), DbError> {
        let inner = self.inner.clone();
        off(move || {
            let _reader = locked(&inner.conn);
            *locked(&inner.writer_interrupt) = None;
            // Closing it rolls back what waits.
            *locked(&inner.writer) = None;
            inner.waiting.store(0, Ordering::SeqCst);
            Ok(())
        })
        .await
    }

    /// Runs one statement that may change something, to its end, and keeps at most `limit` of its
    /// rows. `ticket`: the number the change gets if it waits.
    pub(super) async fn write(&self, sql: &str, values: &[Option<String>], limit: usize, way: &Way, ticket: u64) -> Result<Written, DbError> {
        runnable(sql, false)?;
        if !way.outside && only_outside(sql) {
            let r = refused("SQLite does not run this in a transaction", rusqlite::ffi::SQLITE_ERROR);
            return Err(DbError::Statement(Box::new(Refused { outside: true, ..r })));
        }
        let (inner, sql, values, way) = (self.inner.clone(), sql.to_string(), values.to_vec(), way.clone());
        off(move || {
            inner.writing(|w| {
                inner.free()?;
                inner.stopping.store(false, Ordering::SeqCst);
                if way.outside {
                    let rows = rows(w, &sql, &values, 0, limit)?.0;
                    return Ok(Written { rows, ..Written::default() });
                }
                w.execute_batch("BEGIN").map_err(|e| error(e, ""))?;
                let done = inner.change(w, &sql, &values, limit, &way, ticket);
                if done.is_err() {
                    roll_back(w);
                }
                done
            })
        })
        .await
    }

    /// Commits the change that waits.
    pub(super) async fn commit(&self) -> Result<(), DbError> {
        let inner = self.inner.clone();
        off(move || {
            inner.writing(|w| {
                if !inner.waits() {
                    return Err(DbError::nothing_waits());
                }
                if let Some(message) = inner.ended() {
                    roll_back(w);
                    inner.waiting.store(0, Ordering::SeqCst);
                    return Err(DbError::Ended { message });
                }
                match w.execute_batch("COMMIT") {
                    Err(e) if busy(&e) => Err(DbError::Waits { message: format!("another program is using the file: waited {} s for it. The change still waits", BUSY.as_secs()) }),
                    done => {
                        inner.waiting.store(0, Ordering::SeqCst);
                        // Refused: a foreign key checked only now.
                        roll_back(w);
                        done.map_err(|e| error(e, ""))
                    }
                }
            })
        })
        .await
    }

    /// Rolls back the change that waits, or only the one with that number.
    pub(super) async fn roll_back(&self, ticket: Option<u64>) -> Result<(), DbError> {
        let inner = self.inner.clone();
        off(move || {
            let _reader = locked(&inner.conn);
            let waiting = inner.waiting.load(Ordering::SeqCst);
            if waiting == 0 || ticket.is_some_and(|t| t != waiting) {
                return Ok(());
            }
            if let Some(w) = &*locked(&inner.writer) {
                roll_back(w);
            }
            inner.waiting.store(0, Ordering::SeqCst);
            Ok(())
        })
        .await
    }

    pub(super) async fn export(&self, what: &What, format: Format, to: &Path, count: Arc<AtomicU64>) -> Result<u64, DbError> {
        if let What::Query { sql, .. } = what {
            runnable(sql, true)?;
        }
        let (inner, what, to) = (self.inner.clone(), what.clone(), to.to_path_buf());
        off(move || {
            let c = locked(&inner.conn);
            inner.free()?;
            inner.stopping.store(false, Ordering::SeqCst);
            let (sql, values) = match &what {
                What::Query { sql, values, shape } => (shape.around(sql, Dialect::Sqlite, None)?, values.clone()),
                What::Table(ask) => (browse::all_rows(&c, ask)?, vec![]),
            };
            send_all(&inner, &c, &sql, &values, Out::new(format, &to, count)?).map_err(|e| what.error(e))
        })
        .await
    }

    /// Runs `f` on the connection, off the async workers, when its turn comes.
    async fn on<T: Send + 'static>(&self, f: impl FnOnce(&Connection) -> Result<T, DbError> + Send + 'static) -> Result<T, DbError> {
        let inner = self.inner.clone();
        off(move || {
            let c = locked(&inner.conn);
            inner.free()?;
            f(&c)
        })
        .await
    }

    /// As [`on`](Self::on), but None when a statement is running or a change waits: typing does not
    /// wait for it.
    async fn at_once<T: Send + 'static>(&self, f: impl FnOnce(&Connection) -> Result<T, DbError> + Send + 'static) -> Result<Option<T>, DbError> {
        let inner = self.inner.clone();
        off(move || {
            let c = match inner.conn.try_lock() {
                Ok(c) => c,
                Err(TryLockError::Poisoned(p)) => p.into_inner(),
                Err(TryLockError::WouldBlock) => return Ok(None),
            };
            if inner.waits() {
                return Ok(None);
            }
            f(&c).map(Some)
        })
        .await
    }
}

impl Inner {
    /// Runs a statement in the transaction just opened, then commits it, or leaves it waiting when
    /// it changed something and is to wait.
    fn change(&self, w: &Connection, sql: &str, values: &[Option<String>], limit: usize, way: &Way, ticket: u64) -> Result<Written, DbError> {
        let before = w.total_changes();
        let rows = rows(w, sql, values, 0, limit)?.0;
        // After any other statement SQLite still says the count of the one before.
        let counts = match first_word(sql).as_str() {
            "insert" | "replace" | "update" | "delete" => true,
            "with" => !prepare(w, sql)?.readonly(),
            _ => false,
        };
        let changed = counts.then(|| w.changes());
        // An UPDATE that finds nothing takes the lock all the same.
        let nothing = changed == Some(0) && w.total_changes() == before;
        let wrote = !nothing && w.transaction_state(None::<&str>).map_err(DbError::other)? == TransactionState::Write;
        self.not_stopped()?;
        let mut out = Written { rows, changed, waits_ms: None };
        if wrote && way.wait.is_some() {
            self.waiting.store(ticket, Ordering::SeqCst);
            out.waits_ms = Some(0);
        } else {
            w.execute_batch("COMMIT").map_err(|e| error(e, ""))?;
        }
        Ok(out)
    }
}

fn connection(path: &Path, way: OpenFlags, attached: &Attached) -> Result<Connection, DbError> {
    let made = Connection::open_with_flags(path, way | OpenFlags::SQLITE_OPEN_NO_MUTEX).and_then(ready);
    let made = match made {
        // In WAL mode SQLite writes beside the file even to read it. On a disk that nobody can
        // write to it need not: nothing there changes.
        Err(e) if way.contains(OpenFlags::SQLITE_OPEN_READ_ONLY) && cannot_write_beside(&e) && read_only_disk(path) && nothing_beside(path) => unchanging(path),
        made => made,
    };
    made.and_then(|c| watched(c, !way.contains(OpenFlags::SQLITE_OPEN_READ_ONLY), attached.clone())).map_err(|e| cannot_open(e, path))
}

/// Looks at each file a statement attaches (VACUUM INTO attaches its new file too) before SQLite
/// opens it: Kairo's own are not written, and the others are held, so that nothing else here opens
/// one and drops SQLite's locks. The name must be written out, or it could not be looked at.
fn watched(mut c: Connection, writes: bool, attached: Attached) -> rusqlite::Result<Connection> {
    c.authorizer(Some(move |a: AuthContext<'_>| {
        let name = match a.action {
            AuthAction::Attach { filename } => filename,
            AuthAction::Unknown { code: rusqlite::ffi::SQLITE_ATTACH, .. } => return Authorization::Deny,
            _ => return Authorization::Allow,
        };
        let path = Path::new(name);
        if name.starts_with("file:") || (writes && is_own(path)) {
            return Authorization::Deny;
        }
        if let Ok(m) = std::fs::metadata(path) {
            let id = identity(&m);
            if !locked(&attached).iter().any(|h| h.0 == id) {
                let held = Held::new(id);
                locked(&attached).push(held);
            }
        }
        Authorization::Allow
    }))?;
    Ok(c)
}

fn ready(conn: Connection) -> rusqlite::Result<Connection> {
    conn.busy_timeout(BUSY)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    // Opening reads nothing yet: whether this is a database shows with the first question.
    conn.query_row("pragma schema_version", [], |r| r.get::<_, i64>(0))?;
    Ok(conn)
}

fn cannot_write_beside(e: &rusqlite::Error) -> bool {
    e.sqlite_error().is_some_and(|e| [rusqlite::ffi::SQLITE_CANTOPEN, rusqlite::ffi::SQLITE_READONLY].contains(&(e.extended_code.get() & 0xff)))
}

/// Opens a file that nobody changes, without locks and with nothing written beside it.
fn unchanging(path: &Path) -> rusqlite::Result<Connection> {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file:");
    for b in path.as_os_str().as_bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'.' | b'-' | b'_' => uri.push(*b as char),
            b => uri += &format!("%{b:02x}"),
        }
    }
    uri += "?immutable=1";
    Connection::open_with_flags(uri, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI).and_then(ready)
}

fn read_only_disk(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(p) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return false };
    let mut s = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `p` is a C string and `s` has room for the answer, read only when there is one.
    unsafe { libc::statvfs(p.as_ptr(), s.as_mut_ptr()) == 0 && s.assume_init().f_flag & libc::ST_RDONLY != 0 }
}

/// No changes wait in a WAL file: without locks they would be left out.
fn nothing_beside(path: &Path) -> bool {
    let mut wal = path.as_os_str().to_os_string();
    wal.push("-wal");
    std::fs::metadata(wal).map_or(true, |m| m.len() == 0)
}

/// Refuses what is never run as a statement of the user's, or not while only reading.
fn runnable(sql: &str, reading: bool) -> Result<(), DbError> {
    match first_word(sql).as_str() {
        "" => Err(DbError::other("there is no statement here")),
        w if of_transactions(w) => Err(DbError::other("Kairo opens and closes the transaction itself")),
        // VACUUM INTO writes a new file, from a read-only connection too.
        "vacuum" if reading => Err(DbError::Statement(Box::new(Refused { writes: true, ..refused("VACUUM writes, and this tab only reads", rusqlite::ffi::SQLITE_READONLY) }))),
        _ => Ok(()),
    }
}

/// What a transaction refuses, or takes and does nothing, or cannot undo.
fn only_outside(sql: &str) -> bool {
    match first_word(sql).as_str() {
        "vacuum" | "attach" | "detach" => true,
        "pragma" => {
            const ASKS: [&str; 10] = ["table_info", "table_xinfo", "table_list", "index_list", "index_info", "index_xinfo", "foreign_key_list", "foreign_key_check", "integrity_check", "quick_check"];
            const ACTS: [&str; 4] = ["wal_checkpoint", "optimize", "incremental_vacuum", "shrink_memory"];
            let at = sql.to_ascii_lowercase().find("pragma").map_or(0, |i| i + 6);
            let rest = sql[at..].to_ascii_lowercase();
            let name = rest.split(['=', '(', ';']).next().unwrap_or("").trim();
            let name = name.rsplit('.').next().unwrap_or("").trim();
            ACTS.contains(&name) || (rest.contains(['=', '(']) && !ASKS.contains(&name))
        }
        _ => false,
    }
}

/// Writes every row of a query to `out`.
fn send_all(inner: &Inner, c: &Connection, sql: &str, values: &[Option<String>], mut out: Out) -> Result<u64, DbError> {
    let mut s = bound(c, sql, values)?;
    let columns: Vec<Column> = s.columns().map(|c| column(c.name(), c.decl_type())).collect();
    if columns.is_empty() {
        return Err(DbError::other("this statement gives no rows to export"));
    }
    out.columns(&columns);
    let mut found = s.raw_query();
    while let Some(r) = found.next().map_err(|e| error(e, sql))? {
        let mut row = Vec::with_capacity(columns.len());
        for i in 0..columns.len() {
            let v = r.get_ref(i).map_err(|e| error(e, sql))?;
            row.push((text(v, usize::MAX), matches!(v, ValueRef::Integer(_) | ValueRef::Real(_))));
        }
        let cells: Vec<Cell<'_>> = row
            .iter()
            .map(|(t, number)| match t {
                None => Cell::Null,
                Some(t) if *number => Cell::Bare(t),
                Some(t) => Cell::Text(t),
            })
            .collect();
        out.row(&cells);
        if out.full() {
            inner.not_stopped()?;
            out.flush()?;
        }
    }
    inner.not_stopped()?;
    out.finish()
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

// ----- Errors -----

fn refused(message: impl Into<String>, code: i32) -> Refused {
    Refused { message: message.into(), detail: None, hint: None, system: "SQLite error", code: code.to_string(), place: None, writes: false, outside: false }
}

/// Why a file did not open, in words that say what to look at.
fn cannot_open(e: rusqlite::Error, path: &Path) -> DbError {
    let shown = path.display();
    match e.sqlite_error().map(|e| e.extended_code.get() & 0xff) {
        Some(rusqlite::ffi::SQLITE_NOTADB) => DbError::other(format!("{shown} is not a SQLite database, or it is encrypted")),
        Some(rusqlite::ffi::SQLITE_CANTOPEN) => DbError::other(format!("{shown} cannot be opened: you may not have the right to read it, or, if it is in WAL mode, to write in its folder (SQLite needs that there, even to read)")),
        _ => error(e, ""),
    }
}

fn error(e: rusqlite::Error, sql: &str) -> DbError {
    use rusqlite::{ffi, Error};
    let (code, message, offset) = match e {
        Error::SqlInputError { error, msg, offset, .. } => (error.extended_code.get(), msg, usize::try_from(offset).ok()),
        Error::SqliteFailure(error, msg) => (error.extended_code.get(), msg.unwrap_or_else(|| error.to_string()), None),
        Error::MultipleStatement => return DbError::other("only one statement can run at a time"),
        Error::Empty => return DbError::other("there is no statement here"),
        e => return DbError::other(e),
    };
    match code & 0xff {
        ffi::SQLITE_AUTH => return DbError::other("this file cannot be attached here: it is Kairo's own, or its name is not a plain path written in the statement"),
        ffi::SQLITE_INTERRUPT => return DbError::Stopped,
        ffi::SQLITE_BUSY | ffi::SQLITE_LOCKED => return DbError::other(format!("another program has the file locked: waited {} s for it", BUSY.as_secs())),
        // Not a statement that writes: the file itself needs a repair that writes.
        ffi::SQLITE_READONLY if code != ffi::SQLITE_READONLY => {
            return DbError::other(format!("a program stopped while it was writing this file, and reading it needs a repair first: open it with that program ({message})"));
        }
        _ => {}
    }
    // "cannot change into wal mode from within a transaction".
    let outside = ["within a transaction", "within transaction", "inside a transaction"].iter().any(|w| message.contains(w));
    let place = offset.and_then(|o| sql.get(..o)).map(|before| place(sql, before.chars().count() + 1));
    DbError::Statement(Box::new(Refused { place, writes: code == ffi::SQLITE_READONLY, outside, ..refused(message, code) }))
}

fn busy(e: &rusqlite::Error) -> bool {
    e.sqlite_error().is_some_and(|e| matches!(e.extended_code.get() & 0xff, rusqlite::ffi::SQLITE_BUSY | rusqlite::ffi::SQLITE_LOCKED))
}

fn prepare<'c>(c: &'c Connection, sql: &str) -> Result<Statement<'c>, DbError> {
    c.prepare(sql).map_err(|e| error(e, sql))
}

// ----- Values -----

/// A value given as text. SQLite compares by the type a value has (`7 = '7'` is false), and only
/// a column with a declared type makes them alike: so what is written exactly as a number is one.
/// `007` stays text; in a text column a number is text again.
fn meant(text: &str) -> Value {
    if let Some(n) = text.parse::<i64>().ok().filter(|n| n.to_string() == text) {
        return Value::Integer(n);
    }
    match text.parse::<f64>().ok().filter(|f| f.is_finite() && format!("{f:?}") == text) {
        Some(f) => Value::Real(f),
        None => Value::Text(text.to_string()),
    }
}

/// What is read of a value to be shown: a little more than what is kept, enough for
/// [`Rows::keep`] to see it is cut.
const SHOWN: usize = MAX_VALUE + 4;

/// A value as `sqlite3` writes it, of a long one about its first `most` bytes.
fn text(v: ValueRef<'_>, most: usize) -> Option<String> {
    Some(match v {
        ValueRef::Null => return None,
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(f) if f.is_infinite() => if f > 0.0 { "Inf" } else { "-Inf" }.into(),
        ValueRef::Real(f) => format!("{f:?}"),
        ValueRef::Text(t) => String::from_utf8_lossy(&t[..t.len().min(most)]).into_owned(),
        ValueRef::Blob(b) => {
            const HEX: &[u8; 16] = b"0123456789abcdef";
            let mut out = String::from("x'");
            for byte in b.iter().take(most / 2) {
                out.push(HEX[usize::from(byte >> 4)] as char);
                out.push(HEX[usize::from(byte & 15)] as char);
            }
            out + "'"
        }
    })
}

/// A value kept with its type, for a page's key.
fn whole(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) => Value::Integer(n),
        ValueRef::Real(f) => Value::Real(f),
        ValueRef::Text(t) => Value::Text(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Value::Blob(b.to_vec()),
    }
}

/// A column by its name and declared type; a number when that type says so.
fn column(name: &str, declared: Option<&str>) -> Column {
    let t = declared.unwrap_or("").to_ascii_lowercase();
    // SQLite's own rule for a declared type, in its order.
    let numeric = t.contains("int") || !(t.is_empty() || ["char", "clob", "text", "blob"].iter().any(|w| t.contains(w)));
    Column { name: name.into(), type_name: t, numeric }
}

/// What the values of a column turned out to be.
#[derive(Clone, Copy, Default)]
struct Seen {
    name: Option<&'static str>,
    mixed: bool,
    other: bool,
}

impl Seen {
    fn note(&mut self, v: ValueRef<'_>) {
        let name = match v {
            ValueRef::Null => return,
            ValueRef::Integer(_) => "integer",
            ValueRef::Real(_) => "real",
            ValueRef::Text(_) => "text",
            ValueRef::Blob(_) => "blob",
        };
        self.other |= !matches!(v, ValueRef::Integer(_) | ValueRef::Real(_));
        self.mixed |= self.name.is_some_and(|n| n != name);
        self.name = Some(name);
    }
}

/// A statement ready to run, with its values.
fn bound<'c>(c: &'c Connection, sql: &str, values: &[Option<String>]) -> Result<Statement<'c>, DbError> {
    let mut s = prepare(c, sql)?;
    for i in 1..=s.parameter_count() {
        let n = s.parameter_name(i).and_then(|n| n.strip_prefix('$')).and_then(|n| n.parse::<usize>().ok());
        let Some(v) = n.and_then(|n| values.get(n.checked_sub(1)?)) else {
            // SQLite would take NULL for it, and find nothing, without a word.
            return Err(DbError::other(format!("no value is given for {}: write it as {{{{ask:Label}}}}", s.parameter_name(i).unwrap_or("?"))));
        };
        let v = v.as_deref().map_or(Value::Null, meant);
        s.raw_bind_parameter(i, v).map_err(|e| error(e, sql))?;
    }
    Ok(s)
}

/// Runs a statement and keeps at most `limit` rows; one that writes is still read to its end, as
/// not all of it may be done before. The first `hidden` columns are not in the
/// result: of them, the values in the last row kept come apart, as they are.
fn rows(c: &Connection, sql: &str, values: &[Option<String>], hidden: usize, limit: usize) -> Result<(Rows, Vec<Value>), DbError> {
    let started = Instant::now();
    let mut s = bound(c, sql, values)?;
    let writes = !s.readonly();
    let mut out = Rows { columns: s.columns().skip(hidden).map(|c| column(c.name(), c.decl_type())).collect(), ..Rows::default() };
    let n = out.columns.len();
    let mut seen = vec![Seen::default(); n];
    let (mut held, mut last) = (0, Vec::new());
    let mut found = s.raw_query();
    while let Some(r) = found.next().map_err(|e| error(e, sql))? {
        let get = |i: usize| r.get_ref(i).map_err(|e| error(e, sql));
        let row = (hidden..hidden + n).map(|i| get(i).map(|v| text(v, SHOWN))).collect::<Result<Vec<_>, _>>()?;
        if !out.keep(&mut held, limit, row.iter().map(|v| v.as_deref())) {
            if writes {
                continue;
            }
            break;
        }
        for (i, s) in seen.iter_mut().enumerate() {
            s.note(get(hidden + i)?);
        }
        last = (0..hidden).map(|i| get(i).map(whole)).collect::<Result<_, _>>()?;
    }
    for (c, s) in out.columns.iter_mut().zip(seen) {
        let Some(name) = s.name else { continue };
        // What is there counts for how it is shown: a date column often holds text.
        c.numeric = !s.other;
        if c.type_name.is_empty() && !s.mixed {
            c.type_name = name.into();
        }
    }
    out.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok((out, last))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_take_a_whole_path() {
        let p = |json: &str| serde_json::from_str::<SqliteParams>(json).map_err(|e| e.to_string());
        let ok = p(r#"{"file":" ~/data/app.db "}"#).unwrap();
        assert_eq!((ok.file.as_str(), ok.history), ("~/data/app.db", true));
        assert!(ok.path().is_absolute() && ok.path().ends_with("data/app.db"));
        assert!(!p(r#"{"file":"/x.db","history":false}"#).unwrap().history);
        for bad in [r#"{}"#, r#"{"file":" "}"#, r#"{"file":"app.db"}"#, r#"{"file":"/a\nb"}"#] {
            assert!(p(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_wal_file_that_nobody_changes_is_read_with_nothing_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a b%?#ü.db");
        let c = Connection::open(&p).unwrap();
        c.execute_batch("pragma journal_mode = wal; create table t (a); insert into t values (7)").unwrap();
        assert!(!nothing_beside(&p));
        drop(c);
        assert!(nothing_beside(&p) && !read_only_disk(&p));
        let c = unchanging(&p).unwrap();
        assert_eq!(c.query_row("select a from t", [], |r| r.get::<_, i64>(0)).unwrap(), 7);
        assert!(c.execute("insert into t values (8)", []).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_value_is_a_number_only_when_it_is_written_as_one() {
        for (t, n) in [("7", 7), ("-3", -3), ("0", 0), ("9223372036854775807", i64::MAX)] {
            assert_eq!(meant(t), Value::Integer(n));
        }
        assert_eq!([meant("2.5"), meant("2.0")], [Value::Real(2.5), Value::Real(2.0)]);
        for t in ["007", "+7", "-0", "7 ", "2.50", ".5", "1e3", "inf", "NaN", "", "9223372036854775808", "x' or 1=1"] {
            assert_eq!(meant(t), Value::Text(t.into()), "{t}");
        }
    }

    #[test]
    fn values_as_sqlite_writes_them() {
        let t = |v| text(v, SHOWN).unwrap();
        assert_eq!([t(ValueRef::Integer(-7)), t(ValueRef::Real(3.0)), t(ValueRef::Real(0.1)), t(ValueRef::Real(1e300)), t(ValueRef::Real(f64::NEG_INFINITY))], ["-7", "3.0", "0.1", "1e300", "-Inf"]);
        assert_eq!([t(ValueRef::Blob(&[0, 255])), t(ValueRef::Text(b"a\xff"))], ["x'00ff'", "a\u{fffd}"]);
        assert_eq!(text(ValueRef::Null, SHOWN), None);
        assert!(t(ValueRef::Blob(&vec![1; MAX_VALUE])).len() > MAX_VALUE);
    }

    #[test]
    fn what_a_transaction_does_not_take() {
        for yes in ["vacuum", "VACUUM INTO 'x'", "attach 'a' as b", "pragma foreign_keys = off", "-- x\nPragma main.journal_mode(wal)", "pragma wal_checkpoint", "pragma optimize"] {
            assert!(only_outside(yes), "{yes}");
        }
        for no in ["pragma table_info(t)", "pragma main.table_xinfo('a.b')", "pragma journal_mode", "pragma integrity_check(5)", "update t set a = 'pragma x = 1'", "create table vacuum (a)"] {
            assert!(!only_outside(no), "{no}");
        }
    }

    #[test]
    fn a_declared_type_that_holds_numbers() {
        let n = |t| column("a", Some(t)).numeric;
        assert!(n("INTEGER") && n("bigint") && n("REAL") && n("decimal(10,2)"));
        assert!(!n("VARCHAR(20)") && !n("TEXT") && !n("BLOB") && !column("a", None).numeric);
    }
}
