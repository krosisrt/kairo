//! SQLite files as a query tab opens them (SKEIN-68, docs/postgres/PROPOSAL.md §8, P5): real files
//! in a temporary folder, and a real second program writing to one.

use rusqlite::Connection;
use skein::db::browse::{Ask, Kind, Page, Start};
use skein::db::sqlite::{Sqlite, SqliteParams};
use skein::db::export::{Format, What};
use skein::db::shape::{ColumnFilter, Shape, Sort, Values};
use skein::db::{Database, DbError, Refused, Rows, Way};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Folder(tempfile::TempDir);

impl Folder {
    fn new() -> Folder {
        Folder(tempfile::tempdir().unwrap())
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }
    /// A database made by `sql`, and the connection that made it.
    fn made(&self, name: &str, sql: &str) -> (PathBuf, Connection) {
        let p = self.path(name);
        let c = Connection::open(&p).unwrap();
        c.execute_batch(sql).unwrap();
        (p, c)
    }
}

fn params(p: &Path) -> SqliteParams {
    SqliteParams { file: p.to_str().unwrap().into(), history: true }
}
async fn open(p: &Path) -> Sqlite {
    Sqlite::open(&params(p)).await.unwrap()
}
async fn not_open(p: &Path) -> String {
    match Sqlite::open(&params(p)).await {
        Ok(_) => panic!("{} opened", p.display()),
        Err(e) => e.to_string(),
    }
}
fn refused<T: std::fmt::Debug>(r: Result<T, DbError>) -> Refused {
    match r {
        Err(DbError::Statement(r)) => *r,
        other => panic!("not refused: {other:?}"),
    }
}
fn some(v: &[&str]) -> Vec<Option<String>> {
    v.iter().map(|v| Some(v.to_string())).collect()
}
fn cells(r: &Rows) -> Vec<Vec<&str>> {
    r.rows.iter().map(|r| r.iter().map(|v| v.as_deref().unwrap_or("NULL")).collect()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_does_not_open_says_why_and_is_never_made() {
    let f = Folder::new();
    let gone = f.path("gone.db");
    assert!(not_open(&gone).await.contains("there is no file"));
    assert!(!gone.exists());
    assert!(not_open(f.0.path()).await.contains("is not a file"));
    for (name, text) in [("short.txt", "hello".to_string()), ("long.txt", "not a database\n".repeat(1000))] {
        std::fs::write(f.path(name), text).unwrap();
        let said = not_open(&f.path(name)).await;
        assert!(said.contains("is not a SQLite database"), "{name}: {said}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reading() {
    let f = Folder::new();
    let (p, _) = f.made(
        "shop.db",
        "create table orders (id integer primary key, code text, total decimal(10,2), made date, any_thing);
         insert into orders values (1, '007', 12.5, '2026-12-01', x'00ff'), (2, '7', 3, null, 'x'), (3, null, 1e300, '2026-12-03', 5);",
    );
    let c = open(&p).await;
    let about = c.about();
    assert_eq!((about.database.as_str(), about.dialect), ("shop.db", "sqlite"));
    assert!(about.server.starts_with("SQLite 3."));

    let r = c.read("select *, id * 2 as twice from orders order by id -- all", &[], 10).await.unwrap();
    assert_eq!(cells(&r), [["1", "007", "12.5", "2026-12-01", "x'00ff'", "2"], ["2", "7", "3", "NULL", "x", "4"], ["3", "NULL", "1e300", "2026-12-03", "5", "6"]]);
    let types: Vec<_> = r.columns.iter().map(|c| (c.type_name.as_str(), c.numeric)).collect();
    // A date column holds text here; the last but one has no type and holds several.
    assert_eq!(types, [("integer", true), ("text", false), ("decimal(10,2)", true), ("date", false), ("", false), ("integer", true)]);
    let r = c.read("select id from orders", &[], 2).await.unwrap();
    assert_eq!((r.rows.len(), r.more), (2, true));

    // Values: a number is one, also where no column gives it a type; NULL; nothing is ever SQL.
    let one = |sql: &'static str, v: Vec<Option<String>>| {
        let c = &c;
        async move { cells(&c.read(sql, &v, 10).await.unwrap()).concat().join(",") }
    };
    assert_eq!(one("select id from orders where code = $1", some(&["007"])).await, "1");
    assert_eq!(one("select id from orders where code = $1", some(&["7"])).await, "2");
    assert_eq!(one("select id from orders where id * 2 > $1 and id <> $2 and id * 2 > $1", some(&["2", "3"])).await, "2");
    // The number counts, not which stands first.
    assert_eq!(one("select id from orders where id < $2 and id > $1", some(&["1", "3"])).await, "2");
    assert_eq!(one("select id from orders where code is $1", vec![None]).await, "3");
    assert_eq!(one("select count(*) from orders where code = $1", some(&["' or 1=1 --"])).await, "0");
    let e = c.read("select id from orders where id = :id", &[], 10).await.unwrap_err();
    assert!(e.to_string().contains("no value is given for :id"), "{e}");

    // Errors, with their place; é is two bytes.
    let r = refused(c.read("select 'é',\n  nope from orders", &[], 10).await);
    assert_eq!((r.system, r.code.as_str(), r.place, r.writes), ("SQLite error", "1", Some((2, 3)), false), "{r:?}");
    assert_eq!(refused(c.check("select 1 from nowhere").await).message, "no such table: nowhere");
    assert!(c.read("select 1; select 2", &[], 10).await.unwrap_err().to_string().contains("one statement"));

    let k = c.check("select id, code from orders where id = $1 or id = $2").await.unwrap();
    assert_eq!((k.columns.len(), k.values.len()), (2, 2));
    // Reading a PRAGMA would already act: it is left alone.
    assert_eq!(c.check("/* x */ pragma foreign_keys = on").await.unwrap().columns.len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_written() {
    let f = Folder::new();
    let (p, own) = f.made("a.db", "create table t (n); insert into t values (1);");
    let (other, _) = f.made("b.db", "create table u (n);");
    drop(own);
    let before = (std::fs::read(&p).unwrap(), std::fs::read(&other).unwrap());
    let c = open(&p).await;
    c.read(&format!("attach '{}' as b", other.display()), &[], 10).await.unwrap();
    for sql in ["insert into t values (2)", "update t set n = 2 where 0", "delete from t", "create table x (n)", "drop table t", "insert into b.u values (1)", "with a as (select 1) insert into t select * from a", "pragma user_version = 5"] {
        let r = refused(c.read(sql, &[], 10).await);
        assert!(r.writes, "{sql}: {r:?}");
    }
    let copy = f.path("copy.db");
    for sql in [format!("vacuum into '{}'", copy.display()), format!("-- a\n/* b */ VACUUM main INTO '{}'", copy.display()), format!("/* /* */ VACUUM INTO '{}'", copy.display()), "vacuum".into()] {
        assert!(refused(c.read(&sql, &[], 10).await).writes, "{sql}");
    }
    let none = f.path("none.db");
    assert!(c.read(&format!("attach '{}' as n", none.display()), &[], 10).await.is_err());
    assert!(!copy.exists() && !none.exists());
    // Its name must be one that can be looked at.
    for (sql, values) in [("attach ? as c".to_string(), vec![Some(other.display().to_string())]), (format!("attach 'file:{}' as c", other.display()), vec![])] {
        assert!(c.read(&sql, &values, 10).await.unwrap_err().to_string().contains("cannot be attached"), "{sql}");
    }
    for sql in ["begin", "BEGIN immediate", "savepoint a", "commit"] {
        assert!(c.read(sql, &[], 10).await.unwrap_err().to_string().contains("transaction"), "{sql}");
    }
    assert!(c.read("select load_extension('x')", &[], 10).await.is_err());
    drop(c);
    assert!(before == (std::fs::read(&p).unwrap(), std::fs::read(&other).unwrap()));
}

const ENDLESS: &str = "with recursive n(i) as (select 1 union all select i + 1 from n) select count(*) from n";

#[tokio::test(flavor = "multi_thread")]
async fn stop() {
    let f = Folder::new();
    let (p, _) = f.made("a.db", "create table t (n);");
    let c = std::sync::Arc::new(open(&p).await);
    c.stop(); // Nothing runs: nothing is stopped later.
    assert_eq!(c.read("select 1", &[], 1).await.unwrap().rows.len(), 1);
    let c2 = c.clone();
    let running = tokio::spawn(async move { c2.read(ENDLESS, &[], 10).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    // Typing does not wait for it.
    assert_eq!(c.names(None, "t").await.unwrap(), None);
    assert_eq!(c.columns_of("t").await.unwrap(), None);
    let at = Instant::now();
    c.stop();
    assert_eq!(running.await.unwrap(), Err(DbError::Stopped));
    assert!(at.elapsed() < Duration::from_secs(2));
    assert_eq!(c.columns_of("t").await.unwrap().unwrap().items.len(), 1);
}

/// The other program of `a_wal_file_another_program_writes`: this test binary, started by it.
#[test]
#[ignore = "started by a_wal_file_another_program_writes"]
fn the_other_program() {
    let Ok(p) = std::env::var("SKEIN_TEST_WRITES_TO") else { return };
    let c = Connection::open(&p).unwrap();
    // It never waits: a reader in its way would fail it at once.
    c.busy_timeout(Duration::ZERO).unwrap();
    for i in 0..400 {
        c.execute("insert into t values (?1, ?1)", [i]).unwrap();
        if i % 100 == 99 {
            // What a reader that kept a statement open would hold back.
            let busy: i64 = c.query_row("pragma wal_checkpoint(truncate)", [], |r| r.get(0)).unwrap_or(1);
            println!("checkpoint {i}: busy {busy}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wal_file_another_program_writes() {
    let f = Folder::new();
    let (p, own) = f.made("wal.db", "pragma journal_mode = wal; create table t (a integer primary key, b);");
    drop(own);
    let c = open(&p).await;
    let mut other = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "the_other_program", "--ignored", "--nocapture"])
        .env("SKEIN_TEST_WRITES_TO", &p)
        .spawn()
        .unwrap();
    let (mut seen, mut last) = (vec![], 0);
    let ended = loop {
        let ended = other.try_wait().unwrap();
        let r = c.read("select count(*), coalesce(sum(a = b), 0) from t", &[], 1).await.unwrap();
        let [n, same] = [0, 1].map(|i| r.rows[0][i].as_ref().unwrap().parse::<i64>().unwrap());
        assert!(n >= last && n == same, "{n} after {last}, {same} whole");
        if n > last {
            seen.push(n);
        }
        last = n;
        if let Some(e) = ended {
            break e;
        }
        tokio::time::sleep(Duration::from_millis(3)).await;
    };
    assert!(ended.success(), "the other program was held up");
    assert_eq!(last, 400);
    assert!(seen.len() > 20, "its rows were seen as they came: {seen:?}");
    assert_eq!(c.ended(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_locked_file_is_waited_for_and_two_tabs_share_one() {
    let f = Folder::new();
    let (p, own) = f.made("a.db", "create table t (n); insert into t values (1);");
    let (one, two) = (open(&p).await, open(&p).await);
    // A tab that closes takes no lock of the other's with it.
    drop(one);
    own.execute_batch("begin exclusive").unwrap();
    let at = Instant::now();
    let e = two.read("select * from t", &[], 10).await.unwrap_err();
    assert!(e.to_string().contains("locked"), "{e}");
    assert!((4..9).contains(&at.elapsed().as_secs()), "{:?}", at.elapsed());
    own.execute_batch("commit").unwrap();
    assert_eq!(two.read("select * from t", &[], 10).await.unwrap().rows.len(), 1);
    // And once read, the file is free for the others.
    own.execute_batch("begin exclusive; insert into t values (2); commit").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_goes_or_is_replaced_ends_the_tab() {
    let f = Folder::new();
    let (p, _) = f.made("a.db", "create table t (n);");
    let (new, _) = f.made("new.db", "create table t (n); insert into t values (7);");
    let c = open(&p).await;
    assert_eq!(c.ended(), None);
    std::fs::rename(&new, &p).unwrap();
    assert!(c.ended().unwrap().contains("replaced"));
    assert!(matches!(c.read("select * from t", &[], 10).await, Err(DbError::Ended { .. })));
    assert_eq!(cells(&open(&p).await.read("select * from t", &[], 10).await.unwrap()), [["7"]]);
    let c = open(&p).await;
    std::fs::remove_file(&p).unwrap();
    assert!(c.ended().unwrap().contains("no longer there"));
}

const HELD: &str = "
create table customers (id integer primary key, name text not null, \"order\" text default 'none');
create table \"Order Lines\" (a int, b text, customer int references customers on delete cascade, twice int generated always as (a * 2), primary key (b, a));
create index by_customer on \"Order Lines\" (customer) where a > 0;
create table pairs (k, n int, primary key (k, n)) without rowid;
create view named as select name from customers;
create virtual table notes using fts5(text);
create table points_two (x int, y int, foreign key (x, y) references pairs (k, n));
insert into customers (name) values ('Ada'), ('Bo');";

#[tokio::test(flavor = "multi_thread")]
async fn browsing_and_structure() {
    let f = Folder::new();
    let (p, _) = f.made("held.db", HELD);
    let c = open(&p).await;
    let s = c.schemas().await.unwrap();
    assert_eq!(s.iter().map(|s| (s.name.as_str(), s.first)).collect::<Vec<_>>(), [("main", true)]);
    let all = c.objects("main").await.unwrap().items;
    let all: Vec<_> = all.iter().map(|o| (o.name.as_str(), o.kind, o.rows)).collect();
    // Neither SQLite's own nor the full-text search's five.
    assert_eq!(all, [("customers", Kind::Table, None), ("named", Kind::View, None), ("notes", Kind::Virtual, None), ("Order Lines", Kind::Table, None), ("pairs", Kind::Table, None), ("points_two", Kind::Table, None)]);
    let found = |t: &'static str| {
        let c = &c;
        async move { c.find(t).await.unwrap().items.into_iter().map(|o| o.name).collect::<Vec<_>>() }
    };
    assert_eq!(found("ER").await, ["customers", "Order Lines"]);
    assert_eq!(found("main.pair").await, ["pairs"]);
    assert!(found("other.pair").await.is_empty() && found("sqlite_").await.is_empty());

    let t = c.structure("main", "Order Lines").await.unwrap();
    let columns: Vec<_> = t.columns.iter().map(|c| (c.name.as_str(), c.type_name.as_str(), c.key, c.default.as_deref())).collect();
    assert_eq!(columns, [("a", "INT", true, None), ("b", "TEXT", true, None), ("customer", "INT", false, None), ("twice", "INT", false, Some("generated"))]);
    assert_eq!(t.indexes.len(), 2);
    assert!(t.indexes[0].primary && t.indexes[0].definition == "automatic (b, a)", "{:?}", t.indexes);
    assert!(t.indexes[1].definition.contains("where a > 0"));
    assert_eq!(t.constraints[0].definition, "FOREIGN KEY (customer) REFERENCES customers ON DELETE CASCADE");
    assert!(t.query.unwrap().starts_with("CREATE TABLE \"Order Lines\""));

    let t = c.structure("main", "customers").await.unwrap();
    assert_eq!(t.columns.iter().map(|c| c.nullable).collect::<Vec<_>>(), [false, false, true]);
    assert_eq!(t.columns[2].default.as_deref(), Some("'none'"));
    assert_eq!(t.referenced_by.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Order Lines"]);
    let t = c.structure("main", "pairs").await.unwrap();
    assert!(t.columns.iter().all(|c| !c.nullable));
    assert_eq!(t.referenced_by[0].definition, "FOREIGN KEY (x, y) REFERENCES pairs(k, n)");
    assert_eq!(c.structure("main", "named").await.unwrap().query.as_deref(), Some("CREATE VIEW named as select name from customers"));
    assert_eq!(c.structure("main", "notes").await.unwrap().columns.len(), 1);
    assert!(c.structure("main", "gone").await.is_err());

    // A table's own keys; without the other's columns they mean its primary key.
    let k = c.keys("main", "Order Lines").await.unwrap();
    assert_eq!(k.key, ["b", "a"]);
    let links: Vec<_> = k.links.iter().map(|l| (l.columns.join(","), l.name.as_str(), l.to_columns.join(","))).collect();
    assert_eq!(links, [("customer".to_string(), "customers", "id".to_string())]);
    let k = c.keys("main", "points_two").await.unwrap();
    assert_eq!((k.links.len(), k.links[0].name.as_str(), k.links[0].columns.join(","), k.links[0].to_columns.join(",")), (1, "pairs", "x,y".into(), "k,n".into()));
    assert!(c.keys("main", "customers").await.unwrap().links.is_empty(), "what points to it is not its own");
    assert!(c.keys("main", "gone").await.is_err());

    // Relations: a key without the other's columns means its primary key.
    let r = c.relations("main", None).await.unwrap();
    let tables: Vec<_> = r.tables.iter().map(|t| t.name.as_str()).collect();
    assert_eq!((tables, r.found, r.alone), (vec!["Order Lines", "customers", "points_two", "pairs"], 4, 0));
    let links: Vec<_> = r.links.iter().map(|l| (l.from, l.to, l.from_columns.join(","), l.to_columns.join(","), l.unique, l.optional)).collect();
    assert_eq!(links, [(0, 1, "customer".into(), "id".into(), false, true), (2, 3, "x,y".into(), "k,n".into(), false, true)]);
    let marks: Vec<_> = r.tables[0].columns.iter().map(|c| (c.name.as_str(), c.key, c.foreign)).collect();
    assert_eq!(marks, [("a", true, false), ("b", true, false), ("customer", false, true), ("twice", false, false)]);
    let r = c.relations("main", Some("customers")).await.unwrap();
    assert_eq!((r.tables[0].name.as_str(), r.tables.len(), r.links.len(), r.alone), ("customers", 2, 1, 0));
    assert_eq!((r.links[0].from, r.links[0].to), (1, 0));
    assert!(c.relations("main", Some("gone")).await.is_err());

    // Names.
    let names = |schema: Option<&'static str>, t: &'static str| {
        let c = &c;
        async move { c.names(schema, t).await.unwrap().unwrap().items.into_iter().map(|n| n.sql).collect::<Vec<_>>() }
    };
    assert_eq!(names(None, "or").await, ["\"Order Lines\""]);
    assert_eq!(names(None, "ma").await, ["main"]);
    assert_eq!(names(Some("MAIN"), "p").await, ["pairs", "points_two"]);
    assert!(names(Some("nope"), "").await.is_empty() && names(None, "p_").await.is_empty());
    let of = |t: &'static str| {
        let c = &c;
        async move { c.columns_of(t).await.unwrap().unwrap().items.into_iter().map(|n| n.sql).collect::<Vec<_>>() }
    };
    assert_eq!(of("Customers").await, ["id", "name", "\"order\""]);
    assert_eq!(of("main.[Order Lines]").await, ["a", "b", "customer", "twice"]);
    assert!(of("nope").await.is_empty() && of("nope.customers").await.is_empty() && of("").await.is_empty());

    // What the tab attaches or makes for itself is listed too.
    c.read("create temp table mine (n)", &[], 1).await.unwrap();
    c.read(&format!("attach '{}' as again", p.display()), &[], 1).await.unwrap();
    assert_eq!(c.schemas().await.unwrap().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["main", "temp", "again"]);
    assert_eq!(c.objects("temp").await.unwrap().items.len(), 1);
}

async fn every_page(c: &Sqlite, name: &str, last_first: bool, size: usize) -> (Vec<Vec<String>>, Page) {
    let (mut start, mut all, mut first) = (Start::First, vec![], None);
    for _ in 0..100 {
        let p = c.page(&Ask { schema: "main".into(), name: name.into(), start, last_first, ..Ask::default() }, size).await.unwrap();
        assert!(p.rows.rows.len() <= size);
        all.extend(cells(&p.rows).into_iter().map(|r| r.into_iter().map(String::from).collect::<Vec<_>>()));
        let next = p.next.clone();
        first.get_or_insert(p);
        match next {
            Some(n) => start = n,
            None => return (all, first.unwrap()),
        }
    }
    panic!("{name}: its pages have no end");
}

#[tokio::test(flavor = "multi_thread")]
async fn pages_show_every_row_once() {
    let f = Folder::new();
    let (p, _) = f.made(
        "pages.db",
        "create table plain (id integer primary key, n);
         with recursive i(n) as (select 1 union all select n + 1 from i where n < 25) insert into plain select n * 3, n from i;
         -- SQLite lets a primary key be NULL, more than once.
         create table nulls (k text primary key, n); insert into nulls values (null, 1), ('a', 2), (null, 3), ('b', 4), (null, 5);
         create table taken (rowid text, n); insert into taken values ('x', 1), ('x', 2), ('x', 3);
         create table all_taken (rowid, _rowid_, oid); insert into all_taken values (1, 1, 1), (2, 2, 2), (3, 3, 3);
         create table mixed (k primary key, n) without rowid;
         insert into mixed values (7, 1), ('7', 2), (7.5, 3), ('it''s', 4), (x'00ff', 5), (-1, 6), ('', 7), (9223372036854775807, 8);
         create view seen as select n from plain;",
    );
    let c = open(&p).await;
    let (all, first) = every_page(&c, "plain", false, 10).await;
    assert_eq!((all.len(), first.key.clone(), first.rows.columns.len()), (25, vec!["id".to_string()], 2));
    assert_eq!((all[0][0].as_str(), all[24][0].as_str()), ("3", "75"));
    let (back, _) = every_page(&c, "plain", true, 10).await;
    assert_eq!(back, all.iter().rev().cloned().collect::<Vec<_>>());
    for (name, key, rows) in [("nulls", "rowid", 5), ("taken", "_rowid_", 3), ("mixed", "k", 8)] {
        for last_first in [false, true] {
            let (all, first) = every_page(&c, name, last_first, 2).await;
            assert_eq!(first.key, [key], "{name}");
            let mut n: Vec<_> = all.iter().map(|r| r[1].clone()).collect();
            n.sort();
            assert_eq!(n, (1..=rows).map(|n| n.to_string()).collect::<Vec<_>>(), "{name}, {last_first}");
        }
    }
    for name in ["all_taken", "seen"] {
        let (all, first) = every_page(&c, name, false, 2).await;
        assert!(first.key.is_empty() && matches!(first.next, Some(Start::Skip(2))));
        assert_eq!(all.len(), if name == "seen" { 25 } else { 3 });
    }

    let ask = |filter: &str| Ask { schema: "main".into(), name: "plain".into(), filter: filter.into(), ..Ask::default() };
    assert_eq!(c.page(&ask("n > 20 -- the last"), 10).await.unwrap().rows.rows.len(), 5);
    let r = refused(c.page(&ask("n > 1\n and nope"), 10).await);
    assert_eq!((r.message.as_str(), r.place), ("no such column: nope", Some((2, 6))));
    assert!(c.page(&ask("1); drop table plain; --"), 10).await.is_err());
    let odd = Ask { start: Start::After(vec!["1 or 1=1".into()]), ..ask("") };
    assert!(c.page(&odd, 10).await.unwrap_err().to_string().contains("first page"));
}

fn shape(columns: &[&str], sort: Option<(usize, bool)>, filters: Vec<ColumnFilter>) -> Shape {
    Shape { columns: columns.iter().map(|c| c.to_string()).collect(), sort: sort.map(|(column, down)| Sort { column, down }), filters, count: None }
}

/// OCU-131: over all of the rows, not only the page's.
#[tokio::test(flavor = "multi_thread")]
async fn sorted_and_filtered_by_a_column() {
    let f = Folder::new();
    let (p, _) = f.made(
        "shape.db",
        "create table t (id integer primary key, word text, n real, day text);
         insert into t values (1, 'Beta', 2, '2026-01-05 10:00'), (2, null, 10, '2026-01-06'), (3, 'alpha', null, '2026-01-07'),
           (4, 'it''s', 2, null), (5, 'beta', 3.5, '2026-01-05'), (6, '', -1, '2025-12-31');",
    );
    let c = open(&p).await;
    let names = ["id", "word", "n", "day"];
    let ids = async |shape: Shape, filter: &str| {
        let (mut start, mut all) = (Start::First, vec![]);
        loop {
            let p = c.page(&Ask { schema: "main".into(), name: "t".into(), filter: filter.into(), start, shape: shape.clone(), ..Ask::default() }, 2).await.unwrap();
            assert_eq!(p.rows.columns.len(), 4);
            all.push(cells(&p.rows).iter().map(|r| r[0].to_string()).collect::<String>());
            let Some(next) = p.next else { return all.concat() };
            start = next;
        }
    };
    let by = |sort| shape(&names, sort, vec![]);
    let only = |f: ColumnFilter| shape(&names, None, vec![f]);
    // NULL last both ways; between equals the key decides, over the pages too.
    assert_eq!((ids(by(Some((2, false))), "").await, ids(by(Some((2, true))), "").await), ("614523".into(), "251463".into()));
    assert_eq!(ids(by(Some((2, true))), "id < 5 -- so").await, "2143");
    assert_eq!(ids(only(ColumnFilter { column: 1, has: Some("BET".into()), ..Default::default() }), "").await, "15");
    assert_eq!(ids(only(ColumnFilter { column: 1, has: Some("it's".into()), ..Default::default() }), "").await, "4");
    assert_eq!(ids(only(ColumnFilter { column: 1, only: Some(vec![None, Some("".into())]), ..Default::default() }), "").await, "26");
    assert_eq!(ids(only(ColumnFilter { column: 1, not: vec![Some("beta".into())], ..Default::default() }), "").await, "12346");
    assert_eq!(ids(only(ColumnFilter { column: 2, kind: Values::Number, from: Some("2".into()), to: Some("3.5".into()), ..Default::default() }), "").await, "145");
    assert_eq!(ids(only(ColumnFilter { column: 3, kind: Values::Date, from: Some("2026-01-01".into()), to: Some("2026-01-05".into()), ..Default::default() }), "").await, "15");
    let count = Shape { count: Some(2), ..only(ColumnFilter { column: 0, not: vec![Some("6".into())], ..Default::default() }) };
    let ask = Ask { schema: "main".into(), name: "t".into(), shape: count, ..Ask::default() };
    let counted = c.page(&ask, 200).await.unwrap().rows.rows;
    assert_eq!((counted.len(), &counted[0]), (4, &vec![Some("2.0".to_string()), Some("2".into())]));

    // A query's rows, two columns of one name, and what cannot be asked again so.
    let db = Database::Sqlite(c);
    let sql = "select id as a, n as a from t where id <> $1 order by id -- end";
    let s = shape(&["a", "a"], Some((1, true)), vec![ColumnFilter { column: 0, kind: Values::Number, to: Some("5".into()), ..Default::default() }]);
    let r = db.read(&db.shaped(sql, &s, 2).unwrap(), &some(&["1"]), 2).await.unwrap();
    assert_eq!((cells(&r), r.more, r.columns[1].name.as_str()), (vec![vec!["2", "10.0"], vec!["5", "3.5"]], true, "a"));
    let to = f.path("shaped");
    let what = What::Query { sql: sql.into(), values: some(&["1"]), shape: s };
    assert_eq!(db.export(&what, Format::Csv, &to, Default::default()).await, Ok(4));
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "a,a\n2,10.0\n5,3.5\n4,2.0\n3,\n");
    assert!(db.shaped("delete from t returning *", &shape(&["a"], Some((0, false)), vec![]), 2).is_err());
}

/// A foreign key may leave out the other table's columns: a small file with very many of them, to a column with a
/// very long name or to a table of very many columns.
#[tokio::test(flavor = "multi_thread")]
async fn keys_that_say_little_and_mean_much() {
    let f = Folder::new();
    let (long, columns) = ("n".repeat(100_000), (0..1900).map(|i| format!("c{i} int, ")).collect::<String>());
    let (p, _) = f.made(
        "keys.db",
        &format!(
            "create table named ({long} integer primary key); create table wide ({columns} primary key (c0));
             create table a (id integer primary key, x int{}); create table b (id integer primary key, x int{});",
            ", foreign key (x) references named".repeat(3_000),
            ", foreign key (x) references wide".repeat(20_000),
        ),
    );
    let c = open(&p).await;
    let k = c.keys("main", "a").await.unwrap();
    let text: usize = k.links.iter().flat_map(|l| &l.to_columns).map(String::len).sum();
    assert!(text <= 8 << 20 && k.links.len() > 50 && k.links.iter().all(|l| l.to_columns[0] == long), "{} keys, {text} bytes", k.links.len());
    assert!(c.relations("main", Some("a")).await.unwrap_err().to_string().contains("too long"));
    let at = Instant::now();
    let k = c.keys("main", "b").await.unwrap();
    println!("20,000 keys to a table of 1,900 columns: {:?}", at.elapsed());
    assert_eq!((k.links.len(), k.links[0].to_columns.join(",")), (20_000, "c0".into()));
    assert!(at.elapsed() < Duration::from_secs(4), "{:?}", at.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn thousands_of_tables() {
    let f = Folder::new();
    let mut sql = String::from("begin; create table hub (id integer primary key);");
    for i in 1..=10_000 {
        sql += &format!("create table device_{i:05} (id integer primary key, hub int references hub, note text);");
    }
    let (p, other) = f.made("many.db", &(sql + "commit;"));
    let at = Instant::now();
    let c = open(&p).await;
    let mut said = vec![format!("opening {:?}", at.elapsed())];
    let mut took = |what: &str, at: Instant| {
        let t = at.elapsed();
        said.push(format!("{what} {t:?}"));
        assert!(t < Duration::from_secs(2), "{what}: {t:?}");
    };
    let at = Instant::now();
    assert_eq!(c.objects("main").await.unwrap().items.len(), 10_001);
    took("list", at);
    let at = Instant::now();
    assert!(c.find("device").await.unwrap().more);
    took("search", at);
    let at = Instant::now();
    assert!(c.names(None, "dev").await.unwrap().unwrap().more);
    took("names", at);
    let at = Instant::now();
    assert_eq!(c.columns_of("device_09999").await.unwrap().unwrap().items.len(), 3);
    took("columns", at);
    let at = Instant::now();
    assert_eq!(c.structure("main", "hub").await.unwrap().referenced_by.len(), 10_000);
    took("structure of what all refer to", at);
    let at = Instant::now();
    c.structure("main", "device_05000").await.unwrap();
    took("structure", at);
    let at = Instant::now();
    let r = c.relations("main", None).await.unwrap();
    took("the schema's relations", at);
    assert_eq!((r.tables[0].name.as_str(), r.tables.len(), r.links.len(), r.found), ("hub", 60, 59, 10_001));
    let at = Instant::now();
    assert_eq!(c.relations("main", Some("device_05000")).await.unwrap().tables.len(), 2);
    took("a table's relations", at);
    // Its record asks for its own keys: the tables are looked through once, not for each key.
    for n in [10, 1000] {
        let columns: String = (1..=n).map(|i| format!(", c{i} int references DEVICE_{i:05}")).collect();
        other.execute_batch(&format!("create table wide_{n} (id integer primary key{columns})")).unwrap();
        let at = Instant::now();
        let k = c.keys("main", &format!("wide_{n}")).await.unwrap();
        took(&format!("a table's {n} own keys"), at);
        let last = k.links.iter().find(|l| l.columns == [format!("c{n}")]).unwrap();
        assert_eq!((k.links.len(), last.name.as_str(), last.to_columns.join(",")), (n, format!("device_{n:05}").as_str(), "id".into()));
    }
    println!("SQLite, 10,000 tables: {}", said.join(", "));
}

/// A table with as many foreign keys and unique indexes as it can have: each is read once.
#[tokio::test(flavor = "multi_thread")]
async fn relations_of_a_table_with_very_many_keys() {
    let f = Folder::new();
    const KEYS: usize = 1900;
    let columns: String = (0..KEYS).map(|i| format!(", c{i} int {} references hub", if i % 2 == 0 { "unique" } else { "" })).collect();
    let (p, _) = f.made("wide.db", &format!("create table hub (id integer primary key); create table wide (id integer primary key{columns}, unique (c1, c3), unique (c5, id));"));
    let c = open(&p).await;
    let at = Instant::now();
    let r = c.relations("main", Some("wide")).await.unwrap();
    let took = at.elapsed();
    println!("SQLite, {KEYS} foreign keys in a table: {took:?}");
    assert_eq!((r.tables.len(), r.links.len()), (2, KEYS));
    assert!(r.links.iter().all(|l| l.unique == (l.from_columns[0][1..].parse::<usize>().unwrap() % 2 == 0)));
    assert!(took < Duration::from_secs(2), "{took:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn relations_of_every_kind() {
    let f = Folder::new();
    let (p, _) = f.made(
        "kinds.db",
        "create table person (id integer primary key, boss int references person, mail text unique);
         create table passport (person integer primary key references PERSON (id), country text references country);
         create table badge (id integer primary key, person int not null unique references person, code text references person (mail));
         create table half (id integer primary key, person int references person);
         create unique index some on half (person) where id > 5;
         create table lost (id integer primary key, a int references nowhere);
         create table alone (id integer primary key);",
    );
    let c = open(&p).await;
    let r = c.relations("main", None).await.unwrap();
    let name = |i: usize| r.tables[i].name.as_str();
    let mut links: Vec<_> = r.links.iter().map(|l| (name(l.from), name(l.to), l.from_columns[0].as_str(), l.to_columns[0].as_str(), l.unique, l.optional)).collect();
    links.sort();
    assert_eq!(links, [
        ("badge", "person", "code", "mail", false, true),
        ("badge", "person", "person", "id", true, false),
        // An index on some of the rows does not make them one to one.
        ("half", "person", "person", "id", false, true),
        // A key to a table there is not (`country`) is not drawn.
        ("passport", "person", "person", "id", true, false),
        ("person", "person", "boss", "id", false, true),
    ]);
    assert_eq!((name(0), r.found, r.alone), ("person", 4, 2));
    let none = c.relations("main", Some("alone")).await.unwrap();
    assert!(none.tables.is_empty() && none.links.is_empty());
}

// ----- Writing (P6) -----

const WAIT: Duration = Duration::from_secs(40);

fn at_once() -> Way {
    Way::default()
}
fn waiting(wait: Duration) -> Way {
    Way { outside: false, wait: Some(wait) }
}
fn outside() -> Way {
    Way { outside: true, wait: None }
}
async fn unlocked(p: &Path) -> Arc<Database> {
    let db = Arc::new(Database::Sqlite(open(p).await));
    db.unlock().await.unwrap();
    db
}
/// The one number another program reads.
fn sees(c: &Connection, sql: &str) -> i64 {
    c.query_row(sql, [], |r| r.get(0)).unwrap()
}

const STOCK: &str = "
    create table stock (id integer primary key, name text, n int);
    with recursive g(i) as (select 1 union all select i + 1 from g where i < 1500) insert into stock select i, 'item ' || i, i from g;
    create table parent (id integer primary key);
    create table child (parent int references parent deferrable initially deferred);
    create view names as select id, name from stock;
    create trigger rename instead of update on names begin update stock set name = new.name where id = new.id; end;";

#[tokio::test(flavor = "multi_thread")]
async fn writing() {
    let f = Folder::new();
    for (file, first) in [("a.db", ""), ("wal.db", "pragma journal_mode = wal;")] {
        let (p, other) = f.made(file, &format!("{first}{STOCK}"));
        let db = Arc::new(Database::Sqlite(open(&p).await));
        let run = |sql: &'static str, way: Way| {
            let db = db.clone();
            async move { db.write(sql, &[], 1000, &way).await }
        };
        // Not before it is unlocked.
        assert!(run("delete from stock", at_once()).await.is_err());
        db.unlock().await.unwrap();

        let w = run("update stock set n = 0 where id <= 3", at_once()).await.unwrap();
        assert_eq!((w.changed, w.waits_ms), (Some(3), None), "{file}");
        assert_eq!(sees(&other, "select sum(n) from stock where id <= 4"), 4);
        let w = run("select id from stock", waiting(WAIT)).await.unwrap();
        assert_eq!((w.rows.rows.len(), w.rows.more, w.changed, w.waits_ms), (1000, true, None, None));
        // Nothing found, nothing to wait for; and the lock it took is given back.
        let w = run("delete from stock where id = 0", waiting(WAIT)).await.unwrap();
        assert_eq!((w.changed, w.waits_ms), (Some(0), None));
        other.execute("update stock set n = 4 where id = 4", []).unwrap();

        // It waits: nobody else sees it, and the tab answers nothing else.
        let w = run("update stock set name = 'new' where id = 7 returning id, name", waiting(WAIT)).await.unwrap();
        assert_eq!((cells(&w.rows), w.changed, w.waits_ms), (vec![vec!["7", "new"]], Some(1), Some(40_000)), "{file}");
        assert_eq!(sees(&other, "select count(*) from stock where name = 'new'"), 0);
        assert!(matches!(db.read("select 1", &[], 1).await, Err(DbError::Waits { .. })));
        assert!(matches!(run("select 1", at_once()).await, Err(DbError::Waits { .. })));
        assert_eq!(db.names(None, "st").await, Ok(None));
        db.commit().await.unwrap();
        assert_eq!(sees(&other, "select count(*) from stock where name = 'new'"), 1);
        assert!(db.commit().await.is_err());
        run("delete from stock", waiting(WAIT)).await.unwrap();
        db.roll_back().await.unwrap();
        db.roll_back().await.unwrap();
        assert_eq!(sees(&other, "select count(*) from stock"), 1500);

        // What a trigger does instead counts as a change, though SQLite counts none.
        assert!(run("update names set name = 'x' where id = 1", waiting(WAIT)).await.unwrap().waits_ms.is_some(), "{file}");
        db.commit().await.unwrap();
        // All of it is done, past the rows shown.
        let w = db.write("update stock set n = 9 returning id", &[], 10, &at_once()).await.unwrap();
        assert_eq!((w.rows.rows.len(), w.rows.more, w.changed), (10, true, Some(1500)), "{file}");
        assert_eq!(sees(&other, "select count(*) from stock where n = 9"), 1500);
        // Values, sent apart.
        let nasty = "x'); drop table stock; --";
        let w = db.write("with k as (select $1 as id) insert into parent select id from k", &some(&["50"]), 10, &at_once()).await.unwrap();
        assert_eq!(w.changed, Some(1));
        db.write("update stock set name = $2 where id = $1", &some(&["8", nasty]), 10, &at_once()).await.unwrap();
        assert_eq!(other.query_row("select name from stock where id = 8", [], |r| r.get::<_, String>(0)).unwrap(), nasty);

        // Checked only at the end: nothing is kept, and the next one starts afresh.
        run("insert into child values (77)", waiting(WAIT)).await.unwrap();
        assert!(refused(db.commit().await).message.contains("FOREIGN KEY"));
        assert!(refused(run("insert into child values (77)", at_once()).await).message.contains("FOREIGN KEY"));
        assert_eq!(sees(&other, "select count(*) from child"), 0);
        let w = run("create table made (a)", waiting(WAIT)).await.unwrap();
        assert!(w.waits_ms.is_some() && w.changed.is_none());
        db.commit().await.unwrap();

        // A direct run of a saved query reads, in an unlocked tab too.
        assert!(refused(db.read("delete from stock", &[], 1).await).writes);
        for sql in ["begin", "commit", "savepoint a"] {
            assert!(run(sql, at_once()).await.is_err(), "{sql}");
        }
        // Locked with a change waiting: it is rolled back, and nothing can be changed.
        run("delete from stock", waiting(WAIT)).await.unwrap();
        db.lock().await.unwrap();
        assert_eq!(sees(&other, "select count(*) from stock"), 1500);
        assert!(run("delete from stock", at_once()).await.is_err());
        assert_eq!(db.read("select 1", &[], 1).await.unwrap().rows.len(), 1);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_does_not_wait_for_ever() {
    let f = Folder::new();
    let (p, other) = f.made("a.db", STOCK);
    let db = unlocked(&p).await;
    db.write("delete from stock", &[], 10, &waiting(Duration::from_millis(500))).await.unwrap();
    other.busy_timeout(Duration::ZERO).unwrap();
    assert!(other.execute("delete from parent", []).is_err(), "the file is held");
    tokio::time::sleep(Duration::from_millis(1200)).await;
    other.execute("delete from parent", []).unwrap();
    assert_eq!(sees(&other, "select count(*) from stock"), 1500);
    assert!(db.commit().await.unwrap_err().to_string().contains("rolled back"));
    // The time of one ended by hand does not end the next.
    db.write("delete from stock", &[], 10, &waiting(Duration::from_millis(500))).await.unwrap();
    db.roll_back().await.unwrap();
    db.write("delete from stock where id = 1", &[], 10, &waiting(WAIT)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(900)).await;
    db.commit().await.unwrap();
    assert_eq!(sees(&other, "select count(*) from stock"), 1499);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commit_that_another_program_holds_up_still_waits() {
    let f = Folder::new();
    let (p, other) = f.made("a.db", STOCK);
    let db = unlocked(&p).await;
    // Another program reads: a change can be made, and not committed.
    other.execute_batch("begin; select count(*) from stock").unwrap();
    db.write("delete from stock where id = 1", &[], 10, &waiting(WAIT)).await.unwrap();
    let e = db.commit().await.unwrap_err();
    assert!(matches!(e, DbError::Waits { .. }), "{e:?}");
    other.execute_batch("commit").unwrap();
    db.commit().await.unwrap();
    assert_eq!(sees(&other, "select count(*) from stock"), 1499);
    // Without waiting it fails, and is not left half-way.
    other.execute_batch("begin; select count(*) from stock").unwrap();
    let e = db.write("delete from stock where id = 2", &[], 10, &at_once()).await.unwrap_err();
    assert!(e.to_string().contains("locked"), "{e}");
    other.execute_batch("commit").unwrap();
    assert_eq!(db.write("delete from stock where id = 2", &[], 10, &at_once()).await.unwrap().changed, Some(1));
}

#[tokio::test(flavor = "multi_thread")]
async fn outside_a_transaction_and_files_one_may_not_write() {
    let f = Folder::new();
    let (p, other) = f.made("a.db", STOCK);
    let db = unlocked(&p).await;
    for sql in ["vacuum", "pragma foreign_keys = off", "pragma journal_mode = wal"] {
        assert!(refused(db.write(sql, &[], 10, &waiting(WAIT)).await).outside, "{sql}");
        db.write(sql, &[], 10, &outside()).await.unwrap();
    }
    // It learns of the new mode when it reads the file again.
    assert_eq!(sees(&other, "select count(*) from stock"), 1500);
    assert_eq!(other.query_row("pragma journal_mode", [], |r| r.get::<_, String>(0)).unwrap(), "wal");
    assert_eq!(db.write("pragma table_info(stock)", &[], 10, &waiting(WAIT)).await.unwrap().rows.rows.len(), 3);
    // The keys are not checked any more, as was asked.
    db.write("insert into child values (77)", &[], 10, &at_once()).await.unwrap();

    use std::os::unix::fs::PermissionsExt;
    let (p, _) = f.made("kept.db", STOCK);
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o444)).unwrap();
    // Root may write to any file.
    if std::fs::OpenOptions::new().append(true).open(&p).is_err() {
        let db = Arc::new(Database::Sqlite(open(&p).await));
        assert!(db.unlock().await.unwrap_err().to_string().contains("may not write"));
        assert!(db.write("delete from stock", &[], 10, &at_once()).await.is_err());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_stopped_or_whose_file_goes_changes_nothing() {
    let f = Folder::new();
    let (p, other) = f.made("a.db", STOCK);
    let db = unlocked(&p).await;
    let run = {
        let db = db.clone();
        tokio::spawn(async move { db.write(&format!("insert into parent {ENDLESS}"), &[], 10, &at_once()).await })
    };
    tokio::time::sleep(Duration::from_millis(400)).await;
    db.stop().await.unwrap();
    assert_eq!(run.await.unwrap(), Err(DbError::Stopped));
    assert_eq!(db.write("insert into parent values (1)", &[], 10, &at_once()).await.unwrap().changed, Some(1));
    assert_eq!(sees(&other, "select count(*) from parent"), 1);

    db.write("delete from stock", &[], 10, &waiting(WAIT)).await.unwrap();
    std::fs::rename(&p, f.path("moved.db")).unwrap();
    std::fs::write(&p, "").unwrap();
    assert!(matches!(db.commit().await, Err(DbError::Ended { .. })));
    assert_eq!(sees(&other, "select count(*) from stock"), 1500);
}

#[tokio::test(flavor = "multi_thread")]
async fn exporting() {
    let f = Folder::new();
    let (p, _other) = f.made("a.db", STOCK);
    let db = Arc::new(Database::Sqlite(open(&p).await));
    let to = f.path("out");
    let count = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let query = |sql: &str, values: &[&str]| What::Query { sql: sql.into(), values: some(values), shape: Default::default() };
    let one = "select $1 as n, 'a,b' as t, null as x, x'00ff' as b, 1.5 as n, 9e999 as i, '7' as d";
    db.export(&query(one, &["7"]), Format::Csv, &to, count.clone()).await.unwrap();
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "n,t,x,b,n,i,d\n7,\"a,b\",,x'00ff',1.5,Inf,7\n");
    db.export(&query(one, &["7"]), Format::Json, &to, count.clone()).await.unwrap();
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "[\n{\"n\":7,\"t\":\"a,b\",\"x\":null,\"b\":\"x'00ff'\",\"n_2\":1.5,\"i\":\"Inf\",\"d\":\"7\"}\n]\n");
    // Whole values, all rows, the order and the filter as shown.
    db.export(&query("select replace(hex(zeroblob(400000)), '00', 'x')", &[]), Format::Csv, &to, count.clone()).await.unwrap();
    assert_eq!(std::fs::metadata(&to).unwrap().len(), 400_001 + "replace(hex(zeroblob(400000)), '00', 'x')\n".len() as u64 + 2);
    let table = |filter: &str| What::Table(Ask { schema: "main".into(), name: "stock".into(), filter: filter.into(), last_first: true, ..Ask::default() });
    assert_eq!(db.export(&table("n > 100 -- why"), Format::Csv, &to, count.clone()).await, Ok(1400));
    let text = std::fs::read_to_string(&to).unwrap();
    assert!(text.starts_with("id,name,n\n1500,item 1500,1500\n"), "{}", &text[..60]);
    assert_eq!(count.load(std::sync::atomic::Ordering::Relaxed), 1400);
    assert_eq!(refused(db.export(&table("n > nope"), Format::Csv, &to, count.clone()).await).place, Some((1, 5)));
    // What fails or is stopped leaves the file as it was.
    assert!(refused(db.export(&query("delete from stock returning *", &[]), Format::Csv, &to, count.clone()).await).writes);
    let run = {
        let (db, to) = (db.clone(), to.clone());
        tokio::spawn(async move { db.export(&What::Query { sql: ENDLESS_ROWS.into(), values: vec![], shape: Default::default() }, Format::Csv, &to, count).await })
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    db.stop().await.unwrap();
    assert_eq!(run.await.unwrap(), Err(DbError::Stopped));
    assert!(std::fs::read_to_string(&to).unwrap() == text);
    assert!(!std::fs::read_dir(f.0.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".part")));
}

const ENDLESS_ROWS: &str = "with recursive g(i) as (select 1 union all select i + 1 from g) select i from g";
