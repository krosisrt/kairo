//! Databases in a query tab (SKEIN-68, docs/postgres/PROPOSAL.md): what every kind of database
//! answers, so the tab never depends on one. PostgreSQL ([`postgres`]) and
//! SQLite files on this computer ([`sqlite`]).
//!
//! - Values come and go as text, as the server writes and reads them: every type works, with no
//!   decoder for each.
//! - One statement at a time. [`Database::read`] only reads, whatever the tab may do.
//! - [`Database::write`] works once the tab is unlocked: each statement in a transaction of its own,
//!   committed at once or left waiting for [`Database::commit`], for a time that is always short: a
//!   change that waits holds locks.
//! - What a database holds is asked for bit by bit ([`browse`]).
//! - A result is read up to a limit and kept no further, so a large table cannot fill the memory.

pub mod browse;
pub mod export;
pub mod held;
pub mod postgres;
pub mod sqlite;

use browse::{Ask, Names, Objects, Page, Schema, Structure};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// The text a result may hold in all: past it, no more rows are kept.
const MAX_BYTES: usize = 64 * 1024 * 1024;
/// One value longer than this is cut ([`Rows::cut`] counts them).
const MAX_VALUE: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub name: String,
    /// The type as people write it: `int8`, `text[]`.
    pub type_name: String,
    /// A number: shown aligned right.
    pub numeric: bool,
}

/// What the database says of a statement it has read and not run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub columns: Vec<Column>,
    /// The type of each value it takes (`$1`, `$2`…), in order.
    pub values: Vec<String>,
}

/// How a connection is protected on its way, for the tab to show. What is not protected, or not
/// checked, is never left unsaid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Protection {
    /// In a few words: `encrypted by ssh`, `TLS, certificate not checked`. Empty: nothing travels.
    pub text: String,
    /// The whole of it, when the few words leave something out.
    pub detail: String,
    /// Someone on the way could read it, or stand in for the server: marked.
    pub warn: bool,
}

/// What a tab shows of the database it has open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct About {
    /// The program and its version: `PostgreSQL 18.7`, `SQLite 3.51.1`.
    pub server: String,
    /// The database's own name, or the file's.
    pub database: String,
    /// The SQL the editor colours and splits: `postgres`, `sqlite`.
    pub dialect: &'static str,
    /// The ssh host it goes through.
    pub via: Option<String>,
    /// How it is reached, in words: `direct`, `through bastion`, `a file on this computer`.
    pub route: String,
    pub protection: Protection,
}

/// An open database of any kind: what a query tab talks to.
pub enum Database {
    Postgres(Box<postgres::Postgres>),
    Sqlite(sqlite::Sqlite),
}

/// How a statement that may change something is run.
#[derive(Clone, Debug, Default)]
pub struct Way {
    /// By itself, not in a transaction: what it does cannot be rolled back. For the few statements
    /// that work no other way ([`Refused::outside`]), once the user has said so.
    pub outside: bool,
    /// What it changed waits for [`Database::commit`], this long at most. None: committed at once.
    pub wait: Option<Duration>,
}

/// What a statement did that ran by [`Database::write`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Written {
    pub rows: Rows,
    /// Rows inserted, updated or deleted; None: the statement is not of that kind.
    pub changed: Option<u64>,
    /// It is not committed: it is rolled back by itself after so many milliseconds.
    pub waits_ms: Option<u64>,
}

/// Numbers for the changes that wait: a time that runs out ends its own change and no later one.
static TICKET: AtomicU64 = AtomicU64::new(0);

impl Database {
    /// Lets [`write`](Self::write) work, until [`lock`](Self::lock).
    pub async fn unlock(&self) -> Result<(), DbError> {
        match self {
            Database::Postgres(p) => p.unlock().await,
            Database::Sqlite(s) => s.unlock().await,
        }
    }

    /// Rolls back what waits and lets nothing be changed any more.
    pub async fn lock(&self) -> Result<(), DbError> {
        match self {
            Database::Postgres(p) => p.lock().await,
            Database::Sqlite(s) => s.lock().await,
        }
    }

    /// How long a change may wait for Commit: it holds locks, and in SQLite the whole file's.
    pub fn patience(&self) -> Duration {
        Duration::from_secs(match self {
            Database::Postgres(_) => 60,
            Database::Sqlite(_) => 15,
        })
    }

    /// Runs one statement that may change something. While its change waits, the connection answers
    /// nothing else ([`DbError::Waits`]).
    pub async fn write(self: &Arc<Self>, sql: &str, values: &[Option<String>], limit: usize, way: &Way) -> Result<Written, DbError> {
        let ticket = TICKET.fetch_add(1, Ordering::Relaxed) + 1;
        let mut out = match &**self {
            Database::Postgres(p) => p.write(sql, values, limit, way, ticket).await,
            Database::Sqlite(s) => s.write(sql, values, limit, way, ticket).await,
        }?;
        if out.waits_ms.is_some() {
            let wait = way.wait.unwrap_or_default();
            out.waits_ms = Some(wait.as_millis() as u64);
            let db = Arc::downgrade(self);
            tokio::spawn(async move {
                tokio::time::sleep(wait).await;
                if let Some(db) = db.upgrade() {
                    let _ = db.give_up(Some(ticket)).await;
                }
            });
        }
        Ok(out)
    }

    /// Commits the change that waits. [`DbError::Waits`]: it could not yet, and still waits. Any
    /// other error: it is not committed, or, with [`DbError::Unknown`], nobody can say.
    pub async fn commit(&self) -> Result<(), DbError> {
        match self {
            Database::Postgres(p) => p.commit().await,
            Database::Sqlite(s) => s.commit().await,
        }
    }

    /// Rolls back the change that waits; without one it does nothing.
    pub async fn roll_back(&self) -> Result<(), DbError> {
        self.give_up(None).await
    }

    async fn give_up(&self, ticket: Option<u64>) -> Result<(), DbError> {
        match self {
            Database::Postgres(p) => p.roll_back(ticket).await,
            Database::Sqlite(s) => s.roll_back(ticket).await,
        }
    }

    /// Writes all the rows of a query or a table to a file, reading only. `count` follows it.
    pub async fn export(&self, what: &export::What, format: export::Format, to: &std::path::Path, count: Arc<AtomicU64>) -> Result<u64, DbError> {
        match self {
            Database::Postgres(p) => p.export(what, format, to, count).await,
            Database::Sqlite(s) => s.export(what, format, to, count).await,
        }
    }

    pub fn about(&self) -> About {
        match self {
            Database::Postgres(p) => p.about(),
            Database::Sqlite(s) => s.about(),
        }
    }

    /// Whether the connection has ended, and why.
    pub fn ended(&self) -> Option<String> {
        match self {
            Database::Postgres(p) => p.ended(),
            Database::Sqlite(s) => s.ended(),
        }
    }

    /// Reads a statement without running it.
    pub async fn check(&self, sql: &str) -> Result<Checked, DbError> {
        match self {
            Database::Postgres(p) => p.check(sql).await,
            Database::Sqlite(s) => s.check(sql).await,
        }
    }

    /// Runs one statement, reading only, and keeps at most `limit` rows.
    pub async fn read(&self, sql: &str, values: &[Option<String>], limit: usize) -> Result<Rows, DbError> {
        match self {
            Database::Postgres(p) => p.read(sql, values, limit).await,
            Database::Sqlite(s) => s.read(sql, values, limit).await,
        }
    }

    /// Stops the statement that is running, if one is.
    pub async fn stop(&self) -> Result<(), DbError> {
        match self {
            Database::Postgres(p) => p.stop().await,
            Database::Sqlite(s) => {
                s.stop();
                Ok(())
            }
        }
    }

    pub async fn schemas(&self) -> Result<Vec<Schema>, DbError> {
        match self {
            Database::Postgres(p) => p.schemas().await,
            Database::Sqlite(s) => s.schemas().await,
        }
    }

    /// A schema's tables and views.
    pub async fn objects(&self, schema: &str) -> Result<Objects, DbError> {
        match self {
            Database::Postgres(p) => p.objects(schema).await,
            Database::Sqlite(s) => s.objects(schema).await,
        }
    }

    /// Tables and views by a part of their name, in every schema.
    pub async fn find(&self, text: &str) -> Result<Objects, DbError> {
        match self {
            Database::Postgres(p) => p.find(text).await,
            Database::Sqlite(s) => s.find(text).await,
        }
    }

    pub async fn structure(&self, schema: &str, name: &str) -> Result<Structure, DbError> {
        match self {
            Database::Postgres(p) => p.structure(schema, name).await,
            Database::Sqlite(s) => s.structure(schema, name).await,
        }
    }

    /// At most `size` rows of a table, reading only.
    pub async fn page(&self, ask: &Ask, size: usize) -> Result<Page, DbError> {
        match self {
            Database::Postgres(p) => p.page(ask, size).await,
            Database::Sqlite(s) => s.page(ask, size).await,
        }
    }

    /// Tables, views and schemas whose name begins with `prefix`. None: a statement is running.
    pub async fn names(&self, schema: Option<&str>, prefix: &str) -> Result<Option<Names>, DbError> {
        match self {
            Database::Postgres(p) => p.names(schema, prefix).await,
            Database::Sqlite(s) => s.names(schema, prefix).await,
        }
    }

    /// The columns of a table, named as in the SQL. None: a statement is running.
    pub async fn columns_of(&self, table: &str) -> Result<Option<Names>, DbError> {
        match self {
            Database::Postgres(p) => p.columns_of(table).await,
            Database::Sqlite(s) => s.columns_of(table).await,
        }
    }
}

/// Whether the query history may keep a statement (docs/postgres/PROPOSAL.md §4): never one with
/// PASSWORD in it, in whatever form, nor an address that carries one (`postgresql://user:pw@host`,
/// as a subscription, `dblink` or `COPY … PROGRAM` takes).
pub fn may_keep(sql: &str) -> bool {
    !sql.trim().is_empty() && !sql.to_ascii_uppercase().contains("PASSWORD") && !sql.split("://").skip(1).any(login_in_address)
}

/// Whether what follows `://` starts with `user:password@`. The password may hold anything but a
/// space or a quote, so the last `@` before one of those counts.
fn login_in_address(rest: &str) -> bool {
    let address = rest.split(|c: char| c.is_whitespace() || c == '\'' || c == '"').next().unwrap_or_default();
    address.rsplit_once('@').is_some_and(|(login, _)| login.contains(':'))
}

/// A statement's result.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rows {
    pub columns: Vec<Column>,
    /// None is NULL.
    pub rows: Vec<Vec<Option<String>>>,
    /// The result went on past the limit.
    pub more: bool,
    /// Values too long to be kept whole.
    pub cut: usize,
    pub elapsed_ms: u64,
}

impl Rows {
    /// Keeps a row, unless `limit` rows or [`MAX_BYTES`] are kept already: then it only notes that
    /// there was more. Returns whether the row was kept.
    fn keep<'a>(&mut self, held: &mut usize, limit: usize, row: impl Iterator<Item = Option<&'a str>>) -> bool {
        if self.rows.len() >= limit || *held >= MAX_BYTES {
            self.more = true;
            return false;
        }
        let row = row
            .map(|v| {
                v.map(|v| {
                    let kept = if v.len() > MAX_VALUE {
                        self.cut += 1;
                        let end = (0..=MAX_VALUE).rev().find(|i| v.is_char_boundary(*i)).unwrap_or(0);
                        &v[..end]
                    } else {
                        v
                    };
                    *held += kept.len();
                    kept.to_string()
                })
            })
            .collect();
        self.rows.push(row);
        true
    }
}

/// Why the database refused or failed a statement, in its own words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Refused {
    pub message: String,
    pub detail: Option<String>,
    pub hint: Option<String>,
    /// What its code is of: `SQLSTATE`, `SQLite error`.
    pub system: &'static str,
    pub code: String,
    /// Where in the statement, from 1: line, then column in characters.
    pub place: Option<(usize, usize)>,
    /// It was refused because it would have changed something and may only read.
    pub writes: bool,
    /// It cannot run in a transaction, and did nothing: it may be run by itself ([`Way::outside`]).
    pub outside: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum DbError {
    /// The password is missing or wrong.
    Login { message: String },
    /// The certificate is not trusted: the user decides, as for an ssh host key. `changed`: it is
    /// not the one trusted before.
    Certificate { fingerprint: String, reason: String, changed: bool },
    Statement(Box<Refused>),
    /// The user stopped it.
    Stopped,
    /// The connection is gone. Nothing is run again by itself.
    Ended { message: String },
    /// The connection went while something was being committed: it may be done or not.
    Unknown { message: String },
    /// A change waits for Commit or Roll Back, and does so still.
    Waits { message: String },
    /// The file is no database: it is to be opened as any other file.
    NotDatabase { message: String },
    Other { message: String },
}

impl DbError {
    pub(crate) fn other(e: impl std::fmt::Display) -> DbError {
        DbError::Other { message: e.to_string() }
    }

    fn a_change_waits() -> DbError {
        DbError::Waits { message: "a change waits: Commit it or Roll Back first".into() }
    }

    fn nothing_waits() -> DbError {
        DbError::other("no change waits to be committed: it was rolled back")
    }

    fn locked() -> DbError {
        DbError::other("this tab is read-only: unlock it first")
    }
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DbError::Login { message } | DbError::Ended { message } | DbError::Unknown { message } | DbError::Waits { message } | DbError::NotDatabase { message } | DbError::Other { message } => f.write_str(message),
            DbError::Certificate { fingerprint, reason, .. } => write!(f, "the server's certificate is not trusted: {reason} (SHA-256 {fingerprint})"),
            DbError::Statement(r) => f.write_str(&r.message),
            DbError::Stopped => f.write_str("stopped"),
        }
    }
}

/// Work that waits for a disk, off the async workers.
async fn off<T: Send + 'static>(f: impl FnOnce() -> Result<T, DbError> + Send + 'static) -> Result<T, DbError> {
    tokio::task::spawn_blocking(f).await.map_err(DbError::other)?
}

/// The statements that open and close a transaction: Skein does that itself.
fn of_transactions(word: &str) -> bool {
    matches!(word, "begin" | "start" | "commit" | "end" | "rollback" | "abort" | "savepoint" | "release")
}

/// A statement's first word in lower case, past comments and opening brackets. Empty when there
/// is none.
fn first_word(sql: &str) -> String {
    word_after(sql, after_comment)
}

/// The same as SQLite reads it, whose comments don't nest: a statement behind `/* /* */` is one.
fn first_word_flat(sql: &str) -> String {
    word_after(sql, |s| s[2..].split_once("*/").map_or("", |(_, after)| after))
}

fn word_after(sql: &str, after_comment: fn(&str) -> &str) -> String {
    let mut s = sql;
    loop {
        s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '(');
        if let Some(rest) = s.strip_prefix("--") {
            s = rest.split_once('\n').map_or("", |(_, after)| after);
        } else if s.starts_with("/*") {
            s = after_comment(s);
        } else {
            return s.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_lowercase();
        }
    }
}

/// What follows the `/* … */` that `s` starts with. PostgreSQL's comments nest.
fn after_comment(s: &str) -> &str {
    let (mut depth, mut i, b) = (0usize, 0usize, s.as_bytes());
    while i + 1 < b.len() {
        match &b[i..i + 2] {
            b"/*" => {
                depth += 1;
                i += 2;
            }
            b"*/" => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return &s[i..];
                }
            }
            _ => i += 1,
        }
    }
    ""
}

/// The line and column (from 1) of the `position`-th character of `sql` (from 1).
fn place(sql: &str, position: usize) -> (usize, usize) {
    let before: Vec<char> = sql.chars().take(position.saturating_sub(1)).collect();
    let line = before.iter().filter(|c| **c == '\n').count() + 1;
    let column = before.iter().rev().take_while(|c| **c != '\n').count() + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_word_past_comments() {
        assert_eq!(first_word("  Select 1"), "select");
        assert_eq!(first_word("--: name=\"x\"\n-- more\nwith a as (select 1) select * from a"), "with");
        assert_eq!(first_word("/* a /* nested */ b */ ((VALUES (1)))"), "values");
        assert_eq!(first_word("commit;"), "commit");
        assert_eq!(first_word("-- only a comment"), "");
        assert_eq!(first_word("/* never closed é"), "");
        assert_eq!(first_word(""), "");
        let hidden = "/* /* */ vacuum into 'x' -- */";
        assert_eq!((first_word(hidden).as_str(), first_word_flat(hidden).as_str()), ("", "vacuum"));
        assert_eq!(first_word_flat("/*/ a */ -- b\n (select 1)"), "select");
        assert_eq!(first_word_flat("/* never closed é"), "");
    }

    #[test]
    fn the_history_never_takes_a_password() {
        assert!(may_keep("select * from orders"));
        for no in ["alter role app Password 'x'", "select 1 -- the password", "create user a encrypted PASSWORD $$x$$", "select password_hash from users", "  \n"] {
            assert!(!may_keep(no), "{no}");
        }
        for no in ["create subscription s connection 'postgresql://app:made-up@db1/shop' publication p", "select * from dblink('postgres://a:x/y@h/d', 'select 1')", "select 'http://x.example', 'https://u:t@h'"] {
            assert!(!may_keep(no), "{no}");
        }
        for yes in ["select 'https://example.org:8443/a'", "select 'postgresql://app@db1/shop'", "select * from t where url like 'https://%' and mail = 'a:b@c'"] {
            assert!(may_keep(yes), "{yes}");
        }
    }

    #[test]
    fn the_place_of_an_error() {
        let sql = "select 1,\n  é, nope\nfrom t";
        let at = sql.chars().position(|c| c == 'n').unwrap() + 1;
        assert_eq!(place(sql, at), (2, 6));
        assert_eq!(place(sql, 1), (1, 1));
        assert_eq!(place(sql, 11), (2, 1));
    }

    #[test]
    fn rows_stop_at_the_limit_and_long_values_are_cut() {
        let (mut r, mut held) = (Rows::default(), 0);
        assert!(r.keep(&mut held, 2, [Some("a"), None].into_iter()));
        let long = "é".repeat(MAX_VALUE);
        assert!(r.keep(&mut held, 2, [Some(long.as_str())].into_iter()));
        assert!(!r.keep(&mut held, 2, [Some("c")].into_iter()));
        assert_eq!((r.rows.len(), r.more, r.cut), (2, true, 1));
        assert_eq!(r.rows[0], [Some("a".to_string()), None]);
        assert_eq!(r.rows[1][0].as_ref().unwrap().len(), MAX_VALUE);
    }
}
