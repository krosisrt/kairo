//! The query history of a database host (SKEIN-68, docs/postgres/PROPOSAL.md §4; owner,
//! 2026-12-24): the statements run, when, how long they took and how many rows came. Never a
//! result, never why one failed (a server's message can quote data), and never a statement that may
//! hold a password, a token or a key ([`crate::db::may_keep`]). It goes with its host.
//! A SQLite file opened by itself has no host: its statements are kept by its path
//! (docs/one-app/PLAN.md §9).

use super::{err, now, Store};
use rusqlite::params;
use serde::Serialize;

/// Whose statements: a saved host's, by its id, or a file's, by its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Whose {
    Host(String),
    File(String),
}

impl Whose {
    /// Its table, the column that says whose, and what that holds.
    fn table(&self) -> (&'static str, &'static str, &str) {
        match self {
            Whose::Host(id) => ("query", "connection_id", id),
            Whose::File(path) => ("file_query", "path", path),
        }
    }
}

/// Statements kept for each host, or file.
const KEEP: i64 = 500;
/// A longer text is a script pasted in, not a query to find again.
const MAX_LEN: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Done,
    Failed,
    Stopped,
    /// A change that waited and was not committed. Noted so as soon as it waits: that is what
    /// becomes of it unless [`Store::settle_query`] says otherwise.
    RolledBack,
    /// The connection went while it was being committed.
    Unknown,
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Outcome::Done => "done",
            Outcome::Failed => "failed",
            Outcome::Stopped => "stopped",
            Outcome::RolledBack => "rolledback",
            Outcome::Unknown => "unknown",
        }
    }

    fn parse(s: &str) -> Outcome {
        match s {
            "failed" => Outcome::Failed,
            "stopped" => Outcome::Stopped,
            "rolledback" => Outcome::RolledBack,
            "unknown" => Outcome::Unknown,
            _ => Outcome::Done,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ran {
    pub id: i64,
    pub sql: String,
    pub ran_at: String,
    pub elapsed_ms: i64,
    pub outcome: Outcome,
    /// Rows shown, or changed; `more`: the result went on past them.
    pub rows: i64,
    pub more: bool,
}

impl Store {
    pub(super) fn query_table(&self) -> Result<(), String> {
        self.db
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS query (
                   id INTEGER PRIMARY KEY AUTOINCREMENT,
                   connection_id TEXT NOT NULL REFERENCES connection(id) ON DELETE CASCADE,
                   sql TEXT NOT NULL,
                   ran_at TEXT NOT NULL,
                   elapsed_ms INTEGER NOT NULL,
                   outcome TEXT NOT NULL,
                   row_count INTEGER NOT NULL,
                   more INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS query_connection ON query(connection_id, id);
                 CREATE TABLE IF NOT EXISTS file_query (
                   id INTEGER PRIMARY KEY AUTOINCREMENT,
                   path TEXT NOT NULL,
                   sql TEXT NOT NULL,
                   ran_at TEXT NOT NULL,
                   elapsed_ms INTEGER NOT NULL,
                   outcome TEXT NOT NULL,
                   row_count INTEGER NOT NULL,
                   more INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS file_query_path ON file_query(path, id);
                 CREATE TABLE IF NOT EXISTS query_rule (rule INTEGER NOT NULL);",
            )
            .map_err(err)?;
        self.forget_secrets()
    }

    /// Statements kept under an older rule that this one leaves out are deleted, once (owner,
    /// 2026-12-27), and written over in the file, so nothing of them is left to be read there.
    fn forget_secrets(&self) -> Result<(), String> {
        use crate::db::secrets::RULE;
        let done: i64 = self.db.query_row("SELECT coalesce(max(rule), 0) FROM query_rule", [], |r| r.get(0)).map_err(err)?;
        if done >= RULE {
            return Ok(());
        }
        let was: i64 = self.db.query_row("PRAGMA secure_delete", [], |r| r.get(0)).map_err(err)?;
        let _: i64 = self.db.query_row("PRAGMA secure_delete = ON", [], |r| r.get(0)).map_err(err)?;
        let tx = self.db.unchecked_transaction().map_err(err)?;
        for table in ["query", "file_query"] {
            let gone: Vec<i64> = {
                let mut st = tx.prepare(&format!("SELECT id, sql FROM {table}")).map_err(err)?;
                let all = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(err)?;
                all.filter_map(|r| r.map(|(id, sql)| (!crate::db::may_keep(&sql)).then_some(id)).transpose()).collect::<Result<_, _>>().map_err(err)?
            };
            for id in gone {
                tx.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id]).map_err(err)?;
            }
        }
        tx.execute("DELETE FROM query_rule", []).map_err(err)?;
        tx.execute("INSERT INTO query_rule (rule) VALUES (?1)", [RULE]).map_err(err)?;
        tx.commit().map_err(err)?;
        // The log beside the file held them too. Another Kairo at work on it empties it later.
        let _ = self.db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        let _: i64 = self.db.query_row(&format!("PRAGMA secure_delete = {was}"), [], |r| r.get(0)).map_err(err)?;
        Ok(())
    }

    /// Notes a statement that ran. The one before it run again takes its place. Returns its
    /// number, when it was kept.
    pub fn record_query(&self, whose: &Whose, sql: &str, elapsed_ms: u64, outcome: Outcome, rows: usize, more: bool) -> Result<Option<i64>, String> {
        let sql = sql.trim();
        if !crate::db::may_keep(sql) || sql.len() > MAX_LEN {
            return Ok(None);
        }
        let (table, column, key) = whose.table();
        let tx = self.db.unchecked_transaction().map_err(err)?;
        tx.execute(&format!("DELETE FROM {table} WHERE id = (SELECT max(id) FROM {table} WHERE {column} = ?1) AND sql = ?2"), params![key, sql]).map_err(err)?;
        tx.execute(
            &format!("INSERT INTO {table} ({column}, sql, ran_at, elapsed_ms, outcome, row_count, more) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"),
            params![key, sql, now(), elapsed_ms as i64, outcome.as_str(), rows as i64, more],
        )
        .map_err(err)?;
        let id = tx.last_insert_rowid();
        tx.execute(
            &format!("DELETE FROM {table} WHERE {column} = ?1 AND id NOT IN (SELECT id FROM {table} WHERE {column} = ?1 ORDER BY id DESC LIMIT ?2)"),
            params![key, KEEP],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        Ok(Some(id))
    }

    /// What became of a change that waited.
    pub fn settle_query(&self, whose: &Whose, id: i64, outcome: Outcome) -> Result<(), String> {
        let (table, ..) = whose.table();
        self.db.execute(&format!("UPDATE {table} SET outcome = ?2 WHERE id = ?1"), params![id, outcome.as_str()]).map_err(err)?;
        Ok(())
    }

    /// A host's statements, the last first.
    pub fn queries(&self, whose: &Whose) -> Result<Vec<Ran>, String> {
        let (table, column, key) = whose.table();
        let mut st = self.db.prepare(&format!("SELECT id, sql, ran_at, elapsed_ms, outcome, row_count, more FROM {table} WHERE {column} = ?1 ORDER BY id DESC")).map_err(err)?;
        let rows = st
            .query_map([key], |r| {
                Ok(Ran {
                    id: r.get(0)?,
                    sql: r.get(1)?,
                    ran_at: r.get(2)?,
                    elapsed_ms: r.get(3)?,
                    outcome: Outcome::parse(&r.get::<_, String>(4)?),
                    rows: r.get(5)?,
                    more: r.get(6)?,
                })
            })
            .map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }

    /// Forgets a host's statements.
    pub fn forget_queries(&self, whose: &Whose) -> Result<(), String> {
        let (table, column, key) = whose.table();
        self.db.execute(&format!("DELETE FROM {table} WHERE {column} = ?1"), [key]).map_err(err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::NewConnection;

    fn host(s: &Store, name: &str) -> Whose {
        Whose::Host(s.insert_kind(&NewConnection { name: name.into(), ..Default::default() }, "postgres", &serde_json::json!({ "host": "db", "user": "app" })).unwrap().id)
    }

    fn texts(s: &Store, id: &Whose) -> Vec<String> {
        s.queries(id).unwrap().into_iter().map(|q| q.sql).collect()
    }

    #[test]
    fn statements_are_kept_newest_first_for_their_host_only() {
        let s = Store::memory();
        let (a, b) = (host(&s, "a"), host(&s, "b"));
        assert!(s.record_query(&a, " select 1 ", 3, Outcome::Done, 1, false).unwrap().is_some());
        assert!(s.record_query(&a, "selec 2", 1, Outcome::Failed, 0, false).unwrap().is_some());
        assert!(s.record_query(&b, "select 3", 9, Outcome::Stopped, 0, false).unwrap().is_some());
        assert_eq!(texts(&s, &a), ["selec 2", "select 1"]);
        assert_eq!(s.queries(&b).unwrap()[0].outcome, Outcome::Stopped);
        s.forget_queries(&a).unwrap();
        assert!(texts(&s, &a).is_empty());
        let Whose::Host(id) = &b else { unreachable!() };
        s.delete(id).unwrap();
        assert!(texts(&s, &b).is_empty());
    }

    #[test]
    fn a_files_statements_are_kept_by_its_path() {
        let s = Store::memory();
        let (h, one, two) = (host(&s, "a"), Whose::File("/x/a.db".into()), Whose::File("/y/a.db".into()));
        for w in [&h, &one, &two] {
            s.record_query(w, "select 1", 1, Outcome::Done, 1, false).unwrap();
        }
        let n = s.record_query(&one, "delete from t", 1, Outcome::RolledBack, 2, false).unwrap().unwrap();
        s.settle_query(&one, n, Outcome::Done).unwrap();
        assert_eq!(s.queries(&one).unwrap()[0].outcome, Outcome::Done);
        s.forget_queries(&one).unwrap();
        assert_eq!([texts(&s, &one).len(), texts(&s, &two).len(), texts(&s, &h).len()], [0, 1, 1]);
    }

    #[test]
    fn a_password_is_never_kept() {
        let s = Store::memory();
        let a = host(&s, "a");
        assert!(s.record_query(&a, "alter role app password 'x'", 1, Outcome::Failed, 0, false).unwrap().is_none());
        assert!(s.record_query(&a, "  ", 1, Outcome::Done, 0, false).unwrap().is_none());
        assert!(texts(&s, &a).is_empty());
    }

    #[test]
    fn what_an_older_rule_kept_goes_once_and_from_the_file_too() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("skein.db");
        let made_up = "zq-made-up-for-this-test";
        let file = Whose::File("/x/a.db".into());
        let put = |s: &Store| {
            for (table, column, key) in [("query", "connection_id", s.list().unwrap()[0].id.clone()), ("file_query", "path", "/x/a.db".to_string())] {
                for sql in ["select 1".to_string(), format!("select * from apps where api_key = '{made_up}'")] {
                    s.db.execute(&format!("INSERT INTO {table} ({column}, sql, ran_at, elapsed_ms, outcome, row_count, more) VALUES (?1, ?2, '', 1, 'done', 1, 0)"), params![key, sql]).unwrap();
                }
            }
        };
        let holds = || std::fs::read_dir(dir.path()).unwrap().any(|f| std::fs::read(f.unwrap().path()).unwrap().windows(made_up.len()).any(|w| w == made_up.as_bytes()));
        let host = {
            let s = Store::open(&path).unwrap().0;
            let host = host(&s, "a");
            put(&s);
            s.db.execute("DELETE FROM query_rule", []).unwrap();
            host
        };
        assert!(holds());
        let s = Store::open(&path).unwrap().0;
        assert_eq!([texts(&s, &host), texts(&s, &file)], [["select 1"], ["select 1"]]);
        assert!(!holds());
        // Once: what is there later went through `record_query`.
        put(&s);
        drop(s);
        assert_eq!(texts(&Store::open(&path).unwrap().0, &file).len(), 3);
    }

    #[test]
    fn a_change_that_waited_says_what_became_of_it() {
        let s = Store::memory();
        let a = host(&s, "a");
        let one = s.record_query(&a, "delete from t", 3, Outcome::RolledBack, 7, false).unwrap().unwrap();
        s.record_query(&a, "select 1", 1, Outcome::Done, 1, false).unwrap();
        assert_eq!(s.queries(&a).unwrap()[1].outcome, Outcome::RolledBack);
        s.settle_query(&a, one, Outcome::Done).unwrap();
        let q = s.queries(&a).unwrap();
        assert_eq!((q[0].outcome, q[1].outcome, q[1].rows), (Outcome::Done, Outcome::Done, 7));
    }

    #[test]
    fn the_same_again_is_one_entry_and_the_oldest_go() {
        let s = Store::memory();
        let a = host(&s, "a");
        s.record_query(&a, "select 1", 3, Outcome::Done, 1, false).unwrap();
        s.record_query(&a, "select 1", 5, Outcome::Done, 2, true).unwrap();
        let q = s.queries(&a).unwrap();
        assert_eq!((q.len(), q[0].elapsed_ms, q[0].rows, q[0].more), (1, 5, 2, true));
        for i in 0..KEEP + 5 {
            s.record_query(&a, &format!("select {i} + 1"), 1, Outcome::Done, 1, false).unwrap();
        }
        let kept = texts(&s, &a);
        assert_eq!(kept.len() as i64, KEEP);
        assert_eq!(kept[0], format!("select {} + 1", KEEP + 4));
    }
}
