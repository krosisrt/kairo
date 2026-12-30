//! End to end: the PostgreSQL client (SKEIN-68, docs/postgres/PROPOSAL.md) against real servers,
//! started by the CI (.gitea/workflows/tests.yml):
//! - `SKEIN_TEST_PG_SERVERS`: one server of each maintained version, by name, user postgres;
//! - `SKEIN_TEST_PG=port:socket folder:password`: one on 127.0.0.1 with TLS (self-signed), an md5
//!   login (`md5user`) and a Unix socket that knows `skeintest` by the system's user;
//! - `SKEIN_TEST_SSHD`: the sshd of the other tests, for the way through ssh.
//!
//! Without the variables the tests say so and pass (CI sets SKEIN_REQUIRE_PG).

use skein::askpass::{Kind, Request, Server};
use skein::db::browse::{Ask, Kind as Holds, NameKind, Start};
use skein::db::postgres::{Encryption, PgParams, Postgres, Route, Tls};
use skein::db::export::{Format, What};
use skein::db::shape::{ColumnFilter, Shape, Sort, Values};
use skein::db::{Database, DbError, Refused, Rows, Way};
use skein::tunnels::{Login, Master};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn var(name: &str) -> Option<String> {
    let v = std::env::var(name).ok();
    if v.is_none() {
        assert!(std::env::var_os("SKEIN_REQUIRE_PG").is_none(), "SKEIN_REQUIRE_PG is set but {name} is not");
        eprintln!("{name} not set: skipped (CI sets it)");
    }
    v
}

struct Local {
    port: u16,
    sockets: PathBuf,
    password: String,
}

fn local() -> Option<Local> {
    let v = var("SKEIN_TEST_PG")?;
    let mut p = v.splitn(3, ':');
    Some(Local { port: p.next()?.parse().unwrap(), sockets: p.next()?.into(), password: p.next()?.into() })
}

fn params(host: &str, port: u16, user: &str, tls: Tls) -> PgParams {
    PgParams { host: host.into(), port, database: "postgres".into(), user: user.into(), tls, via: None, history: true }
}

/// A server of one version, given a minute to start.
async fn version(name: &str) -> Postgres {
    let p = params(name, 5432, "postgres", Tls::Prefer);
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        match Postgres::connect(&p, Route::Direct, Some("skein-test"), None).await {
            Ok(c) => return c,
            Err(e) if Instant::now() > until => panic!("{name}: {e}"),
            Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
        }
    }
}

fn refused<T: std::fmt::Debug>(r: Result<T, DbError>) -> Refused {
    match r {
        Err(DbError::Statement(r)) => *r,
        other => panic!("not the server's refusal: {other:?}"),
    }
}

fn failed(r: Result<Postgres, DbError>) -> DbError {
    r.err().expect("the connection should fail")
}

fn cells(r: &Rows) -> Vec<Vec<&str>> {
    r.rows.iter().map(|r| r.iter().map(|v| v.as_deref().unwrap_or("NULL")).collect()).collect()
}

fn some(v: &[&str]) -> Vec<Option<String>> {
    v.iter().map(|v| Some(v.to_string())).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_from_every_maintained_version() {
    let Some(servers) = var("SKEIN_TEST_PG_SERVERS") else { return };
    for name in servers.split_whitespace() {
        let c = version(name).await;
        assert!(c.version().starts_with(name.trim_start_matches("pg")), "{name} says {}", c.version());
        assert_eq!(c.encryption(), Encryption::None, "the plain image offers no TLS");
        reading(&c, name).await;
        values(&c, name).await;
        never_writes(&c, name).await;
        browsing(name).await;
        writing(name).await;
        exporting(name).await;
        assert!(c.ended().is_none(), "{name}");
    }
}

async fn reading(c: &Postgres, name: &str) {
    // Any type comes as the server writes it.
    let r = c.read("select 1::int8 as n, 'é'::text as t, null::text as x, array['a','b c'] as a, '{\"k\": 1}'::jsonb as j, true as b;", &[], 100).await.unwrap();
    assert_eq!(cells(&r), [["1", "é", "NULL", "{a,\"b c\"}", "{\"k\": 1}", "t"]], "{name}");
    let types: Vec<_> = r.columns.iter().map(|c| (c.name.as_str(), c.type_name.as_str())).collect();
    assert_eq!(types, [("n", "int8"), ("t", "text"), ("x", "text"), ("a", "text[]"), ("j", "jsonb"), ("b", "bool")]);
    assert!(!r.more && r.cut == 0);

    // The limit: exactly it, one under it, and across the batches.
    let all = c.read("select * from generate_series(1, 1200)", &[], 1200).await.unwrap();
    assert_eq!((all.rows.len(), all.more), (1200, false), "{name}");
    let cut = c.read("select * from generate_series(1, 1201)", &[], 1200).await.unwrap();
    assert_eq!((cut.rows.len(), cut.more), (1200, true));
    assert_eq!(cut.rows[1199][0].as_deref(), Some("1200"));
    // A result without an end stops at the limit too (in the select list: in FROM the server
    // makes the whole set before its first row).
    let started = Instant::now();
    assert!(c.read("select generate_series(1, 2000000000)", &[], 10).await.unwrap().more);
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());

    // Not a query, but rows all the same.
    let plan = c.read("explain select 1", &[], 100).await.unwrap();
    assert_eq!(plan.columns[0].name, "QUERY PLAN");
    assert!(!plan.rows.is_empty());
    assert_eq!(cells(&c.read("show transaction_read_only", &[], 10).await.unwrap()), [["on"]]);
    // A setting lasts to the next statement, as in psql.
    c.read("set application_name = 'other'", &[], 10).await.unwrap();
    assert_eq!(cells(&c.read("show application_name", &[], 10).await.unwrap()), [["other"]]);

    // Mistakes come in the server's words, with their place.
    let r = refused(c.read("select relname,\n  relnam\nfrom pg_class", &[], 10).await);
    assert_eq!((r.code.as_str(), r.place), ("42703", Some((2, 3))), "{name}: {r:?}");
    assert!(r.message.contains("relnam") && r.hint.is_some(), "{r:?}");
    assert_eq!(refused(c.read("select 1/0", &[], 10).await).code, "22012");
    // Checked, not run: the division is not reached.
    let k = c.check("select 1/0 as z, $1::date as d").await.unwrap();
    assert_eq!((k.columns.len(), k.values.as_slice()), (2, &["date".to_string()][..]));
    assert_eq!(refused(c.check("selec 1").await).code, "42601");
    // Fine again after each.
    assert_eq!(cells(&c.read("select 1", &[], 10).await.unwrap()), [["1"]]);
}

async fn values(c: &Postgres, name: &str) {
    // Sent apart from the SQL: a quote is only a quote. With the row limit too.
    let nasty = "x'; drop table t; --";
    let r = c.read("select $1::text as v, g from generate_series(1, $2::int) g", &some(&[nasty, "700"]), 600).await.unwrap();
    assert_eq!((r.rows.len(), r.more), (600, true), "{name}");
    assert_eq!(r.rows[599], some(&[nasty, "600"]));
    // The type comes from the statement; NULL is a value.
    let r = c.read("select oid from pg_class where relname = $1 and relpages >= $2", &some(&["pg_class", "0"]), 10).await.unwrap();
    assert_eq!(r.rows.len(), 1);
    assert_eq!(cells(&c.read("select $1::int is null", &[None], 10).await.unwrap()), [["t"]]);
    // One it cannot read, and the wrong number of them.
    assert_eq!(refused(c.read("select $1::int", &some(&["twelve"]), 10).await).code, "22P02");
    assert!(matches!(c.read("select $1::int", &[], 10).await, Err(DbError::Other { .. })));
    assert_eq!(cells(&c.read("select 1", &[], 10).await.unwrap()), [["1"]]);
}

async fn never_writes(c: &Postgres, name: &str) {
    for sql in [
        "create table skein_no (a int)",
        "with w as (select 1) select * into skein_no from w",
        "/* x */ do $$ begin create table skein_no (a int); end $$",
        "select set_config('transaction_read_only', 'off', false), lo_create(0)",
    ] {
        refused(c.read(sql, &[], 10).await);
    }
    // A mistake is not taken for a write.
    assert!(!refused(c.read("select nope", &[], 10).await).writes);
    // A session made to write by default, as an unlocked tab's may be (P6): a read, which is what
    // a direct run of a saved query is, still cannot.
    c.read("set session characteristics as transaction read write", &[], 10).await.unwrap();
    c.read("set default_transaction_read_only = off", &[], 10).await.unwrap();
    for sql in ["create table skein_no (a int)", "create table skein_no as select 1"] {
        let r = refused(c.read(sql, &[], 10).await);
        assert!(r.writes && r.code == "25006", "{name}: {r:?}");
    }
    // With values too, whatever is in them.
    for sql in ["insert into pg_class (relname) values ($1)", "with w as (delete from pg_class where relname = $1 returning 1) select * from w"] {
        assert!(c.read(sql, &some(&["x'); create table skein_no (a int); --"]), 10).await.is_err(), "{name}: {sql}");
    }
    // Two in one text, and a transaction of the user's own.
    assert_eq!(refused(c.read("select 1; create table skein_no (a int)", &[], 10).await).code, "42601");
    for sql in ["commit", "-- x\nBEGIN", "rollback and chain", "copy pg_class to stdout", "copy pg_class from stdin", " ; ".trim_matches([' ', ';'])] {
        assert!(matches!(c.read(sql, &[], 10).await, Err(DbError::Other { .. })), "{name}: {sql}");
    }
    let r = c.read("select count(*) from pg_class where relname = 'skein_no'", &[], 10).await.unwrap();
    assert_eq!(cells(&r), [["0"]], "{name}");
}

/// What the tests of browsing look at, made with a plain connection: Skein's own only reads.
const SHOP: &str = r#"
create schema sales;
create table sales.region (id int primary key, name text not null unique);
insert into sales.region select g, 'region ' || g from generate_series(1, 3) g;
create table sales."Order Lines" (
  region_id int references sales.region, id bigint generated always as identity, "Note" varchar(40) default 'none',
  total numeric(10, 2) check (total >= 0), twice numeric generated always as (total * 2) stored, primary key (region_id, id));
comment on table sales."Order Lines" is 'What was ordered';
comment on column sales."Order Lines".total is 'With tax';
insert into sales."Order Lines" (region_id, total) select 1 + g % 3, g from generate_series(1, 1201) g;
create index on sales."Order Lines" (total) where total > 100;
create view sales.large as select o.*, r.name from sales."Order Lines" o join sales.region r on r.id = o.region_id where o.total > 1000;
create materialized view sales.kept as select count(*) as n from sales.region;
create table sales.events (at date not null, what text) partition by range (at);
create table sales.events_2025 partition of sales.events for values from ('2025-01-01') to ('2026-01-01');
create table sales.events_2026 partition of sales.events for values from ('2026-01-01') to ('2027-01-01');
create table sales.log (line int);
insert into sales.log select generate_series(1, 700);
analyze sales."Order Lines";
"#;

async fn owner(server: &str, database: &str) -> tokio_postgres::Client {
    let config = format!("host={server} user=postgres password=skein-test dbname={database}");
    let (client, connection) = tokio_postgres::connect(&config, tokio_postgres::NoTls).await.unwrap();
    tokio::spawn(connection);
    client
}

/// A database of the test's own on `server`, holding `sql`, and Skein's connection to it.
async fn made(server: &str, database: &str, sql: &str) -> Postgres {
    let admin = owner(server, "postgres").await;
    admin.batch_execute(&format!("drop database if exists {database}")).await.unwrap();
    admin.batch_execute(&format!("create database {database}")).await.unwrap();
    owner(server, database).await.batch_execute(sql).await.unwrap();
    let p = PgParams { database: database.into(), ..params(server, 5432, "postgres", Tls::Prefer) };
    Postgres::connect(&p, Route::Direct, Some("skein-test"), None).await.unwrap()
}

fn of(name: &str) -> Ask {
    Ask { schema: "sales".into(), name: name.into(), ..Ask::default() }
}

async fn browsing(server: &str) {
    let c = made(server, "shop", SHOP).await;
    let schemas: Vec<_> = c.schemas().await.unwrap().into_iter().map(|s| (s.name, s.system, s.first)).collect();
    let is = |name: &str, system, first| (name.to_string(), system, first);
    assert_eq!(schemas, [is("public", false, true), is("sales", false, false), is("information_schema", true, false), is("pg_catalog", true, false)], "{server}");

    // The list: partitions are left to their table, and the counts are estimates or nothing.
    let list = c.objects("sales").await.unwrap();
    let names: Vec<_> = list.items.iter().map(|o| (o.name.as_str(), o.kind)).collect();
    let all = [("Order Lines", Holds::Table), ("events", Holds::Partitioned), ("kept", Holds::Materialized), ("large", Holds::View), ("log", Holds::Table), ("region", Holds::Table)];
    assert_eq!((names.as_slice(), list.more), (&all[..], false), "{server}");
    assert_eq!((list.items[0].rows, list.items[3].rows), (Some(1201), None), "{server}");
    assert!(c.objects("nope").await.unwrap().items.is_empty());
    let found = |o: skein::db::browse::Objects| o.items.into_iter().map(|o| (o.schema + "." + &o.name, o.partition)).collect::<Vec<_>>();
    assert_eq!(found(c.find("ORDER").await.unwrap()), [("sales.Order Lines".to_string(), false)]);
    assert_eq!(found(c.find("sal.2026").await.unwrap()), [("sales.events_2026".to_string(), true)]);

    structure(&c, server).await;
    pages(&c, server).await;
    shaped(server).await;
    backslashes(server).await;
    completing(c, server).await;
}

async fn structure(c: &Postgres, server: &str) {
    let s = c.structure("sales", "Order Lines").await.unwrap();
    assert_eq!((s.kind, s.rows, s.comment.as_deref()), (Holds::Table, Some(1201), Some("What was ordered")), "{server}");
    let columns: Vec<_> = s.columns.iter().map(|c| (c.name.as_str(), c.type_name.as_str(), c.nullable, c.default.as_deref().unwrap_or(""))).collect();
    assert_eq!(
        columns,
        [
            ("region_id", "integer", false, ""),
            ("id", "bigint", false, "identity"),
            ("Note", "character varying(40)", true, "'none'::character varying"),
            ("total", "numeric(10,2)", true, ""),
            ("twice", "numeric", true, "generated: (total * (2)::numeric)"),
        ],
        "{server}"
    );
    assert_eq!(s.columns.iter().map(|c| c.key).collect::<Vec<_>>(), [true, true, false, false, false], "{server}");
    assert_eq!(s.columns[3].comment.as_deref(), Some("With tax"));
    assert_eq!(s.indexes.iter().map(|i| (i.primary, i.unique, i.valid)).collect::<Vec<_>>(), [(true, true, true), (false, false, true)], "{server}: {:?}", s.indexes);
    assert!(s.indexes[1].definition.contains("WHERE (total > "), "{:?}", s.indexes);
    let rules: Vec<_> = s.constraints.iter().map(|k| k.definition.as_str()).collect();
    assert_eq!(rules, ["PRIMARY KEY (region_id, id)", "FOREIGN KEY (region_id) REFERENCES sales.region(id)", "CHECK (total >= 0::numeric)"], "{server}");
    let region = c.structure("sales", "region").await.unwrap();
    assert_eq!(region.referenced_by.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["sales.\"Order Lines\""], "{server}");
    let events = c.structure("sales", "events").await.unwrap();
    assert_eq!((events.partitioned_by.as_deref(), events.partitions.len(), events.more_partitions), (Some("RANGE (at)"), 2, false), "{server}");
    assert_eq!(events.partitions[0].definition, "FOR VALUES FROM ('2025-01-01') TO ('2026-01-01')");
    assert!(c.structure("sales", "large").await.unwrap().query.unwrap().contains("JOIN sales.region"));
    assert!(c.structure("sales", "gone").await.unwrap_err().to_string().contains("sales.gone"));

    // A table's own keys, not those that point to it.
    let k = c.keys("sales", "Order Lines").await.unwrap();
    assert_eq!(k.key, ["region_id", "id"], "{server}");
    let links: Vec<_> = k.links.iter().map(|l| (l.columns.join(","), format!("{}.{}", l.schema, l.name), l.to_columns.join(","))).collect();
    assert_eq!(links, [("region_id".to_string(), "sales.region".to_string(), "id".to_string())], "{server}");
    let k = c.keys("sales", "region").await.unwrap();
    assert_eq!((k.key.join(","), k.links.len()), ("id".into(), 0), "{server}");
    assert_eq!(c.keys("sales", "gone").await.unwrap(), Default::default(), "{server}");

    // Relations: the schema's, then around one table.
    let r = c.relations("sales", None).await.unwrap();
    assert_eq!(r.tables.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Order Lines", "region"], "{server}");
    assert_eq!((r.found, r.alone), (2, 2), "{server}: events and log");
    let l = &r.links[0];
    assert_eq!((r.links.len(), l.from, l.to, l.unique, l.optional), (1, 0, 1, false, false), "{server}");
    assert_eq!((l.from_columns.join(","), l.to_columns.join(",")), ("region_id".into(), "id".into()), "{server}");
    let marks: Vec<_> = r.tables[0].columns.iter().take(3).map(|c| (c.name.as_str(), c.key, c.foreign)).collect();
    assert_eq!(marks, [("region_id", true, true), ("id", true, false), ("Note", false, false)], "{server}");
    let r = c.relations("sales", Some("region")).await.unwrap();
    assert_eq!((r.tables[0].name.as_str(), r.tables.len(), r.links.len(), r.alone), ("region", 2, 1, 0), "{server}");
    assert!(c.relations("sales", Some("log")).await.unwrap().tables.is_empty(), "{server}");
    assert!(c.relations("sales", Some("gone")).await.unwrap_err().to_string().contains("sales.gone"), "{server}");
    assert_eq!(c.relations("nope", None).await.unwrap(), Default::default(), "{server}");
}

/// The filter a foreign key leads to (ui/src/sessions/lib/record.ts, `leadsTo`), for a value with a backslash
/// and a quote, on a server that reads a backslash as itself and on one that does not.
async fn backslashes(server: &str) {
    for setting in ["on", "off"] {
        let set = format!("alter database shop set standard_conforming_strings = {setting}");
        if let Err(e) = owner(server, "shop").await.batch_execute(&set).await {
            println!("{server}: {setting}: {e}");
            continue;
        }
        let p = PgParams { database: "shop".into(), ..params(server, 5432, "postgres", Tls::Prefer) };
        let c = Postgres::connect(&p, Route::Direct, Some("skein-test"), None).await.unwrap();
        let rows = |filter: &str| Ask { filter: filter.into(), ..of("Order Lines") };
        assert!(c.page(&rows(r#""Note" = E'\\'' or true --'"#), 5).await.unwrap().rows.rows.is_empty(), "{server}, {setting}");
        assert_eq!(c.page(&rows(r"'C:\' = E'C:\\'"), 5).await.is_ok(), setting == "on", "{server}, {setting}");
        // Plain quotes alone let the value end the text there.
        let plain = c.page(&rows(r#""Note" = '\'' or true --'"#), 5).await.unwrap();
        assert_eq!(plain.rows.rows.is_empty(), setting == "on", "{server}, {setting}");
    }
}

async fn pages(c: &Postgres, server: &str) {
    // By the primary key: every row once, in its order, forwards and backwards.
    for last_first in [false, true] {
        let mut ask = Ask { last_first, ..of("Order Lines") };
        let (mut sizes, mut seen) = (vec![], vec![]);
        loop {
            let p = c.page(&ask, 500).await.unwrap();
            assert_eq!(p.key, ["region_id", "id"], "{server}");
            sizes.push(p.rows.rows.len());
            seen.extend(p.rows.rows.iter().map(|r| (r[0].clone().unwrap().parse::<i64>().unwrap(), r[1].clone().unwrap().parse::<i64>().unwrap())));
            let Some(next) = p.next else { break };
            assert!(matches!(next, Start::After(_)));
            ask.start = next;
        }
        assert_eq!(sizes, [500, 500, 201], "{server}");
        assert!(seen.windows(2).all(|w| if last_first { w[0] > w[1] } else { w[0] < w[1] }), "{server}");
    }
    // Without a key: by their number.
    let first = c.page(&of("log"), 500).await.unwrap();
    assert_eq!((first.key.len(), first.next.clone()), (0, Some(Start::Skip(500))));
    let second = c.page(&Ask { start: first.next.unwrap(), ..of("log") }, 500).await.unwrap();
    assert_eq!((second.rows.rows.len(), second.next), (200, None));
    assert_eq!(c.page(&of("large"), 500).await.unwrap().rows.rows.len(), 201);
    // A filter: SQL as after `where`, with the next page of it, and mistakes in their place.
    let mut ask = Ask { filter: "total > 100 or \"Note\" is null -- all but the first".into(), ..of("Order Lines") };
    ask.start = c.page(&ask, 1000).await.unwrap().next.unwrap();
    assert_eq!(c.page(&ask, 1000).await.unwrap().rows.rows.len(), 101, "{server}");
    let bad = |filter: &str| Ask { filter: filter.into(), ..of("Order Lines") };
    let r = refused(c.page(&bad("total > 1\n  and nope = 2"), 500).await);
    assert_eq!((r.code.as_str(), r.place), ("42703", Some((2, 7))), "{server}: {r:?}");
    assert_eq!(refused(c.page(&bad("true); drop table sales.log; --"), 500).await).code, "42601");
    // Not lo_create: before 16 the server lets it write in a read-only transaction.
    assert!(refused(c.page(&bad(r#"nextval('sales."Order Lines_id_seq"') > 0"#), 500).await).writes, "{server}");
    // A key of another shape than the table's.
    assert!(c.page(&Ask { start: Start::After(vec!["1".into()]), ..of("Order Lines") }, 5).await.is_err());
}

/// OCU-131: every kind of column that can be asked about, sorted and filtered by the server.
async fn shaped(server: &str) {
    let c = made(
        server,
        "shaped",
        r#"create type mood as enum ('low', 'high');
           create table t (id int primary key, word varchar(20), n numeric, at timestamptz, yes boolean, how mood, doc json, many int[]);
           insert into t values
             (1, 'Beta', 2, '2026-01-05 10:00+00', true, 'high', '{"a": 1}', '{1,2}'),
             (2, null, 10, '2026-01-06 00:00+00', false, 'low', null, null),
             (3, 'C:\it''s', null, null, null, null, '[]', '{}'),
             (4, 'beta', 2, '2026-01-04 23:59+00', true, 'low', '{"a": 1}', '{1}');"#,
    )
    .await;
    c.read("set timezone = 'UTC'", &[], 1).await.unwrap();
    let names = ["id", "word", "n", "at", "yes", "how", "doc", "many"].map(String::from).to_vec();
    let ids = async |sort: Option<(usize, bool)>, filters: Vec<ColumnFilter>| {
        let shape = Shape { columns: names.clone(), sort: sort.map(|(column, down)| Sort { column, down }), filters, count: None };
        let (mut start, mut all) = (Start::First, String::new());
        loop {
            let ask = Ask { schema: "public".into(), name: "t".into(), start, shape: shape.clone(), ..Ask::default() };
            let p = c.page(&ask, 3).await.unwrap_or_else(|e| panic!("{server}: {shape:?}: {e}"));
            all.extend(p.rows.rows.iter().map(|r| r[0].clone().unwrap()));
            let Some(next) = p.next else { break };
            start = next;
        }
        // The same as a query's rows.
        let db = Database::Postgres(Box::new(Postgres::connect(&PgParams { database: "shaped".into(), ..params(server, 5432, "postgres", Tls::Prefer) }, Route::Direct, Some("skein-test"), None).await.unwrap()));
        db.read("set timezone = 'UTC'", &[], 1).await.unwrap();
        let r = db.read(&db.shaped("select * from t where id <> $1 order by id;".trim_end_matches(';'), &shape, 100).unwrap(), &some(&["99"]), 100).await.unwrap_or_else(|e| panic!("{server}: {shape:?}: {e}"));
        assert_eq!(r.rows.len(), all.len(), "{server}: {shape:?}");
        // A column's values as a query's, the most first, and that there are others.
        let count = Shape { count: Some(1), ..shape };
        let r = db.read(&db.shaped("select * from t where id <> $1", &count, 1).unwrap(), &some(&["99"]), 1).await.unwrap_or_else(|e| panic!("{server}: {count:?}: {e}"));
        assert_eq!((r.rows.len() == 1, r.more), (!all.is_empty(), all.len() > 1), "{server}: {count:?}: {r:?}");
        all
    };
    assert_eq!((ids(Some((2, false)), vec![]).await, ids(Some((2, true)), vec![]).await), ("1423".into(), "2143".into()), "{server}");
    assert_eq!((ids(Some((5, false)), vec![]).await, ids(Some((3, true)), vec![]).await), ("2413".into(), "2143".into()), "{server}: an enum in its own order");
    let f = |column, kind, from: &str, to: &str| ColumnFilter { column, kind, from: Some(from.into()), to: Some(to.into()), ..Default::default() };
    assert_eq!(ids(None, vec![f(2, Values::Number, "2", "9.5")]).await, "14", "{server}");
    assert_eq!(ids(None, vec![f(0, Values::Number, "1.5", "3")]).await, "23", "{server}: between two whole numbers");
    assert_eq!(ids(None, vec![f(3, Values::Date, "2026-01-05", "2026-01-05")]).await, "1", "{server}: a day to its end");
    let has = |column, v: &str| ColumnFilter { column, has: Some(v.into()), ..Default::default() };
    assert_eq!((ids(None, vec![has(1, "BET")]).await, ids(None, vec![has(1, r"\it's")]).await, ids(None, vec![has(6, "\"a\"")]).await), ("14".into(), "3".into(), "14".into()), "{server}");
    let only = |column, v: &[Option<&str>]| ColumnFilter { column, only: Some(v.iter().map(|v| v.map(String::from)).collect()), ..Default::default() };
    assert_eq!((ids(None, vec![only(4, &[Some("true")])]).await, ids(None, vec![only(4, &[Some("false"), None])]).await), ("14".into(), "23".into()), "{server}");
    assert_eq!((ids(None, vec![only(7, &[Some("{1,2}")])]).await, ids(None, vec![only(6, &[Some("[]")]), has(1, "it")]).await), ("1".into(), "3".into()), "{server}");
    assert_eq!(ids(None, vec![ColumnFilter { column: 1, not: vec![Some("beta".into())], ..Default::default() }]).await, "123", "{server}");
    // What each column holds, JSON too, which knows no equal.
    for (count, first, n) in [(1, None, 4), (4, Some("true"), 3), (6, Some("{\"a\": 1}"), 3)] {
        let ask = Ask { schema: "public".into(), name: "t".into(), shape: Shape { columns: names.clone(), count: Some(count), ..Default::default() }, ..Ask::default() };
        let r = c.page(&ask, 200).await.unwrap().rows.rows;
        assert_eq!(r.len(), n, "{server}: {r:?}");
        if first.is_some() {
            assert_eq!((r[0][0].as_deref(), r[0][1].as_deref()), (first, Some("2")), "{server}");
        }
    }
}

async fn completing(c: Postgres, server: &str) {
    let listed = |n: Option<skein::db::browse::Names>| n.unwrap().items.into_iter().map(|n| (n.sql, n.kind)).collect::<Vec<_>>();
    assert_eq!(listed(c.names(None, "SAL").await.unwrap()), [("sales".to_string(), NameKind::Schema)], "{server}");
    assert_eq!(listed(c.names(Some("Sales"), "or").await.unwrap()), [("\"Order Lines\"".to_string(), NameKind::Table)], "{server}");
    assert!(listed(c.names(Some("\"Sales\""), "").await.unwrap()).is_empty(), "in quotes it is another schema");
    assert!(listed(c.names(None, "pg_cl").await.unwrap()).contains(&("pg_class".to_string(), NameKind::Table)));
    // What a name alone does not find is not offered alone.
    assert!(listed(c.names(None, "region").await.unwrap()).is_empty());
    let columns = listed(c.columns_of("SALES.\"Order Lines\"").await.unwrap());
    assert_eq!(columns.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["region_id", "id", "\"Note\"", "total", "twice"], "{server}");
    for none in ["region", "sales.", "\"open", "a.b.c.d", "x'); --"] {
        assert!(listed(c.columns_of(none).await.unwrap()).is_empty(), "{server}: {none}");
    }
    // Typing does not wait for a statement that runs, and does not disturb it.
    let c = Arc::new(c);
    let run = {
        let c = c.clone();
        tokio::spawn(async move { c.read("select pg_sleep(1.5)", &[], 1).await })
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    let started = Instant::now();
    assert!(c.names(None, "a").await.unwrap().is_none() && c.columns_of("pg_class").await.unwrap().is_none());
    assert!(started.elapsed() < Duration::from_millis(300), "{server}");
    assert!(run.await.unwrap().is_ok());
}

// ----- Writing (P6) -----

/// A change waits this long in the tests, unless they are about the time itself.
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

const STOCK: &str = r#"
create table stock (id int primary key, name text not null, n int default 0);
insert into stock select g, 'item ' || g, g from generate_series(1, 1500) g;
create table parent (id int primary key);
create table child (parent int references parent deferrable initially deferred);
create type size as enum ('small', 'large');
create table typed (at date, tags text[], size size, j jsonb, ok bool, "a""b" numeric);
create function touch(k int) returns int language sql as 'update stock set n = -1 where id = k returning id';
create procedure in_steps() language plpgsql as $$ begin insert into parent values (900); commit; insert into parent values (901); end $$;
create function gone() returns trigger language plpgsql as $$ begin perform pg_terminate_backend(pg_backend_pid()); return null; end $$;
create table fatal (a int);
create constraint trigger at_commit after insert on fatal deferrable initially deferred for each row execute function gone();
"#;

/// A tab's connection to `database`, unlocked.
async fn unlocked(server: &str, database: &str) -> Arc<Database> {
    let p = PgParams { database: database.into(), ..params(server, 5432, "postgres", Tls::Prefer) };
    let db = Arc::new(Database::Postgres(Box::new(Postgres::connect(&p, Route::Direct, Some("skein-test"), None).await.unwrap())));
    db.unlock().await.unwrap();
    db
}

/// The one value another connection sees.
async fn sees(c: &tokio_postgres::Client, sql: &str) -> String {
    match c.simple_query(sql).await.unwrap().into_iter().find_map(|m| if let tokio_postgres::SimpleQueryMessage::Row(r) = m { Some(r.get(0).unwrap_or("NULL").to_string()) } else { None }) {
        Some(v) => v,
        None => panic!("no row: {sql}"),
    }
}

async fn writing(server: &str) {
    let locked = Database::Postgres(Box::new(made(server, "writes", STOCK).await));
    let other = owner(server, "writes").await;
    // Not before it is unlocked, and not after it is locked again.
    let locked = Arc::new(locked);
    assert!(locked.write("delete from stock", &[], 10, &at_once()).await.is_err());
    let db = unlocked(server, "writes").await;
    let run = |sql: &'static str, way: Way| {
        let db = db.clone();
        async move { db.write(sql, &[], 1000, &way).await }
    };

    // Committed at once, with its count.
    let w = run("update stock set n = 0 where id <= 3", at_once()).await.unwrap();
    assert_eq!((w.changed, w.waits_ms, w.rows.columns.len()), (Some(3), None, 0), "{server}");
    assert_eq!(sees(&other, "select sum(n) from stock where id <= 4").await, "4");
    // A read in an unlocked tab waits for nothing; nor does a write that found nothing to change.
    let w = run("select id from stock", waiting(WAIT)).await.unwrap();
    assert_eq!((w.rows.rows.len(), w.rows.more, w.changed, w.waits_ms), (1000, true, None, None));
    let w = run("delete from stock where id = 0", waiting(WAIT)).await.unwrap();
    assert_eq!((w.changed, w.waits_ms), (Some(0), None), "{server}");

    // It waits: nobody else sees it, and the connection answers nothing else.
    let w = run("update stock set name = 'new' where id = 7 returning id, name", waiting(WAIT)).await.unwrap();
    assert_eq!((cells(&w.rows), w.changed, w.waits_ms), (vec![vec!["7", "new"]], Some(1), Some(40_000)), "{server}");
    assert_eq!(sees(&other, "select name from stock where id = 7").await, "item 7");
    assert!(matches!(db.read("select 1", &[], 1).await, Err(DbError::Waits { .. })));
    assert!(matches!(run("select 1", at_once()).await, Err(DbError::Waits { .. })));
    assert!(matches!(db.schemas().await, Err(DbError::Waits { .. })));
    assert_eq!(db.names(None, "st").await, Ok(None));
    db.commit().await.unwrap();
    assert_eq!(sees(&other, "select name from stock where id = 7").await, "new");
    assert!(db.commit().await.is_err(), "once only");
    // Rolled back, and then again: nothing happens.
    run("delete from stock", waiting(WAIT)).await.unwrap();
    db.roll_back().await.unwrap();
    db.roll_back().await.unwrap();
    assert_eq!(sees(&other, "select count(*) from stock").await, "1500");
    assert_eq!(cells(&db.read("select 1", &[], 1).await.unwrap()), [["1"]]);

    time_limit(server, &db, &other).await;
    whole_statements(server, &db, &other).await;
    with_values(server, &db, &other).await;
    outside_a_transaction(server, &db, &other).await;

    // What the server checks only at the end: its words, and nothing is kept.
    run("insert into child values (77)", waiting(WAIT)).await.unwrap();
    assert_eq!(refused(db.commit().await).code, "23503");
    assert_eq!(refused(run("insert into child values (77)", at_once()).await).code, "23503");
    assert_eq!(sees(&other, "select count(*) from child").await, "0");
    // A direct run of a saved query reads, in an unlocked tab too.
    assert!(refused(db.read("delete from stock", &[], 1).await).writes);
    for sql in ["begin", "commit", "savepoint a", "copy stock to stdout"] {
        assert!(run(sql, at_once()).await.is_err(), "{sql}");
    }
    assert_eq!(refused(run("delete from stock; select 1", at_once()).await).code, "42601");
    // Locked with a change waiting: it is rolled back.
    run("delete from stock", waiting(WAIT)).await.unwrap();
    db.lock().await.unwrap();
    assert_eq!(sees(&other, "select count(*) from stock").await, "1499");
    assert!(run("delete from stock", at_once()).await.is_err());

    stopping(server, &other).await;
    lost(server, &other).await;
}

async fn time_limit(server: &str, db: &Arc<Database>, other: &tokio_postgres::Client) {
    db.write("delete from stock", &[], 10, &waiting(Duration::from_millis(600))).await.unwrap();
    // Its rows are locked for the others until then.
    other.batch_execute("set lock_timeout = '100ms'").await.unwrap();
    assert!(other.batch_execute("update stock set n = 1 where id = 1").await.is_err(), "{server}");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    other.batch_execute("update stock set n = 1 where id = 1").await.unwrap();
    let e = db.commit().await.unwrap_err();
    assert!(e.to_string().contains("rolled back"), "{e}");
    // The time of one that was ended by hand does not end the next.
    db.write("delete from stock", &[], 10, &waiting(Duration::from_millis(600))).await.unwrap();
    db.roll_back().await.unwrap();
    db.write("update stock set n = 5 where id = 1", &[], 10, &waiting(WAIT)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1000)).await;
    db.commit().await.unwrap();
    assert_eq!(sees(other, "select n from stock where id = 1").await, "5", "{server}");
}

/// Past the limit of rows shown, the rest is still done.
async fn whole_statements(server: &str, db: &Arc<Database>, other: &tokio_postgres::Client) {
    let w = db.write("update stock set n = 9 returning id", &[], 10, &at_once()).await.unwrap();
    assert_eq!((w.rows.rows.len(), w.rows.more, w.changed), (10, true, Some(1500)), "{server}");
    assert_eq!(sees(other, "select count(*) from stock where n = 9").await, "1500");
    // A function that writes, from a select: all of its rows too.
    let w = db.write("select touch(id) from stock order by id", &[], 10, &waiting(WAIT)).await.unwrap();
    assert!(w.waits_ms.is_some() && w.rows.more && w.changed.is_none(), "{w:?}");
    db.commit().await.unwrap();
    assert_eq!(sees(other, "select count(*) from stock where n = -1").await, "1500", "{server}");
    // A WITH that writes, which a cursor does not take.
    let w = db.write("with w as (update stock set n = 2 where id < 4 returning id) select count(*) from w", &[], 10, &at_once()).await.unwrap();
    assert_eq!((cells(&w.rows), w.changed), (vec![vec!["3"]], None), "{server}");
    assert_eq!(sees(other, "select count(*) from stock where n = 2").await, "3");
    // What makes something.
    let w = db.write("create table made as select 1 as a", &[], 10, &waiting(WAIT)).await.unwrap();
    assert!(w.waits_ms.is_some() && w.changed.is_none());
    db.commit().await.unwrap();
    assert_eq!(sees(other, "select a from made").await, "1");
}

async fn with_values(server: &str, db: &Arc<Database>, other: &tokio_postgres::Client) {
    let nasty = "x'); drop table stock; --";
    let v = [Some("2026-01-02".to_string()), Some("{a,\"b c\"}".into()), Some("large".into()), Some(format!("{{\"k\": \"{nasty}\"}}")), None, Some("1.50".into())];
    let w = db.write("insert into typed values ($1, $2, $3, $4, $5, $6) returning at, tags, size, j->>'k' as k, ok, \"a\"\"b\"", &v, 10, &waiting(WAIT)).await.unwrap();
    assert_eq!((cells(&w.rows), w.changed), (vec![vec!["2026-01-02", "{a,\"b c\"}", "large", nasty, "NULL", "1.50"]], Some(1)), "{server}");
    db.commit().await.unwrap();
    let w = db.write("update stock set name = $2 where id = $1", &some(&["8", nasty]), 10, &at_once()).await.unwrap();
    assert_eq!(w.changed, Some(1));
    assert_eq!(sees(other, "select name from stock where id = 8").await, nasty, "{server}");
    let w = db.write("with w as (delete from stock where id = $1 returning id) select id from w", &some(&["9"]), 10, &at_once()).await.unwrap();
    assert_eq!(cells(&w.rows), [["9"]]);
    // A value that is none, twice: what was prepared for the first is not in the way.
    for _ in 0..2 {
        assert_eq!(refused(db.write("update stock set n = $1", &some(&["many"]), 10, &at_once()).await).code, "22P02", "{server}");
    }
    let left = db.read("select count(*) from pg_prepared_statements where from_sql", &[], 1).await.unwrap();
    assert_eq!(cells(&left), [["0"]], "{server}");
    assert!(db.write("explain delete from stock where id = $1", &some(&["1"]), 10, &at_once()).await.is_err());
}

async fn outside_a_transaction(server: &str, db: &Arc<Database>, other: &tokio_postgres::Client) {
    let run = |sql: &'static str, way: Way| {
        let db = db.clone();
        async move { db.write(sql, &[], 10, &way).await }
    };
    for sql in ["vacuum stock", "create index concurrently by_name on stock (name)", "call in_steps()"] {
        assert!(refused(run(sql, waiting(WAIT)).await).outside, "{server}: {sql}");
        let w = run(sql, outside()).await.unwrap();
        assert_eq!((w.waits_ms, w.changed), (None, None), "{server}: {sql}");
    }
    assert_eq!(sees(other, "select count(*) from pg_indexes where indexname = 'by_name'").await, "1");
    assert_eq!(sees(other, "select count(*) from parent where id >= 900").await, "2", "{server}");
    // Two statements in one text still do not run.
    assert_eq!(refused(run("vacuum stock; drop table stock", outside()).await).code, "42601");
    assert!(!refused(run("vacuum nope", outside()).await).outside);
    // The next one is in a transaction again.
    run("delete from stock", waiting(WAIT)).await.unwrap();
    db.roll_back().await.unwrap();
    assert_eq!(sees(other, "select count(*) from stock").await, "1499");
}

async fn stopping(server: &str, other: &tokio_postgres::Client) {
    let db = unlocked(server, "writes").await;
    let run = {
        let db = db.clone();
        tokio::spawn(async move { db.write("update stock set n = 1000 where id = 1 and pg_sleep(60) is not null", &[], 10, &at_once()).await })
    };
    tokio::time::sleep(Duration::from_millis(700)).await;
    db.stop().await.unwrap();
    assert_eq!(run.await.unwrap(), Err(DbError::Stopped), "{server}");
    // Pressed just as it ends: stopped and undone, or done; what is said is what is there.
    for i in 0..15u64 {
        other.batch_execute("update stock set n = 0 where id = 1").await.unwrap();
        let run = {
            let db = db.clone();
            tokio::spawn(async move { db.write("update stock set n = 1000 where id = 1 and pg_sleep(0.01) is not null", &[], 10, &at_once()).await })
        };
        tokio::time::sleep(Duration::from_millis(2 * i)).await;
        db.stop().await.unwrap();
        let said = match run.await.unwrap() {
            Ok(_) => "1000",
            Err(DbError::Stopped) => "0",
            e => panic!("{e:?}"),
        };
        assert_eq!(sees(other, "select n from stock where id = 1").await, said, "{server} after {} ms", 2 * i);
    }
}

/// The connection goes: while a change waits, and while one is being committed.
async fn lost(server: &str, other: &tokio_postgres::Client) {
    let db = unlocked(server, "writes").await;
    let pid = cells(&db.read("select pg_backend_pid()", &[], 1).await.unwrap())[0][0].to_string();
    db.write("delete from stock", &[], 10, &waiting(WAIT)).await.unwrap();
    other.simple_query(&format!("select pg_terminate_backend({pid})")).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(db.ended().is_some(), "{server}");
    assert!(matches!(db.commit().await, Err(DbError::Ended { .. })), "{server}");
    assert_eq!(sees(other, "select count(*) from stock").await, "1499");
    // The server goes away in the middle of COMMIT: nobody can say what it did.
    for way in [waiting(WAIT), at_once()] {
        let db = unlocked(server, "writes").await;
        let waits = way.wait.is_some();
        let w = db.write("insert into fatal values (1)", &[], 10, &way).await;
        let e = if waits { w.map(|_| ()).unwrap(); db.commit().await } else { w.map(|_| ()) };
        assert!(matches!(e, Err(DbError::Unknown { .. })), "{server}: {e:?}");
        assert!(db.ended().is_some());
    }
    // And during a statement that is in no transaction.
    let db = unlocked(server, "writes").await;
    let e = db.write("do $$ begin perform pg_terminate_backend(pg_backend_pid()); perform pg_sleep(5); end $$", &[], 10, &outside()).await;
    assert!(matches!(e, Err(DbError::Unknown { .. })), "{server}: {e:?}");
    // In a transaction it is only lost: that one is rolled back.
    let db = unlocked(server, "writes").await;
    let e = db.write("do $$ begin perform pg_terminate_backend(pg_backend_pid()); perform pg_sleep(5); end $$", &[], 10, &at_once()).await;
    assert!(matches!(e, Err(DbError::Ended { .. })), "{server}: {e:?}");
}

async fn exporting(server: &str) {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("out");
    let db = Database::Postgres(Box::new(made(server, "exports", SHOP).await));
    let count = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let query = |sql: &str, values: &[&str]| What::Query { sql: sql.into(), values: some(values), shape: Default::default() };
    let one = "select $1::int as n, 'a,b' as t, null as x, true as b, '{\"k\": [1]}'::jsonb as j, 'NaN'::float8 as f, 1.10 as n, '' as e";
    assert_eq!(db.export(&query(one, &["7"]), Format::Csv, &to, count.clone()).await, Ok(1));
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "n,t,x,b,j,f,n,e\n7,\"a,b\",,t,\"{\"\"k\"\": [1]}\",NaN,1.10,\"\"\n", "{server}");
    db.export(&query(one, &["7"]), Format::Json, &to, count.clone()).await.unwrap();
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "[\n{\"n\":7,\"t\":\"a,b\",\"x\":null,\"b\":true,\"j\":{\"k\": [1]},\"f\":\"NaN\",\"n_2\":1.10,\"e\":\"\"}\n]\n", "{server}");
    // Past every limit of the grid, and a value longer than the grid keeps.
    let many = query("select g, repeat('x', case g when 5 then 300000 else 1 end) from generate_series(1, 25000) g", &[]);
    assert_eq!(db.export(&many, Format::Csv, &to, count.clone()).await, Ok(25_000));
    let text = std::fs::read_to_string(&to).unwrap();
    assert_eq!((text.lines().count(), text.lines().nth(5).unwrap().len(), text.lines().last()), (25_001, 300_002, Some("25000,x")), "{server}");
    assert_eq!(count.load(std::sync::atomic::Ordering::Relaxed), 25_000);
    // A table, filtered and in the order shown; an error in the filter has its place.
    let lines = |filter: &str| What::Table(Ask { filter: filter.into(), last_first: true, start: Start::Skip(5), ..of("Order Lines") });
    assert_eq!(db.export(&lines("total <= 700 -- why"), Format::Csv, &to, count.clone()).await, Ok(700));
    let text = std::fs::read_to_string(&to).unwrap();
    assert!(text.lines().nth(1).unwrap().starts_with("3,"), "{server}: {}", text.lines().nth(1).unwrap());
    assert_eq!(refused(db.export(&lines("total > nope"), Format::Csv, &to, count.clone()).await).place, Some((1, 9)));
    // It writes nothing in the database, and an export that fails leaves the file as it was.
    assert!(refused(db.export(&query("delete from sales.log returning *", &[]), Format::Csv, &to, count.clone()).await).writes);
    assert!(db.export(&query("set work_mem = 1000", &[]), Format::Csv, &to, count.clone()).await.is_err());
    assert_eq!(cells(&db.read("select count(*) from sales.log", &[], 1).await.unwrap()), [["700"]]);
    assert!(std::fs::read_to_string(&to).unwrap() == text && std::fs::read_dir(dir.path()).unwrap().count() == 1, "{server}");
    // Stopped.
    let (db, to2) = (Arc::new(db), to.clone());
    let run = {
        let db = db.clone();
        tokio::spawn(async move { db.export(&What::Query { sql: "select g, pg_sleep(0.001) from generate_series(1, 1000000) g".into(), values: vec![], shape: Default::default() }, Format::Csv, &to2, count).await })
    };
    tokio::time::sleep(Duration::from_millis(700)).await;
    db.stop().await.unwrap();
    assert_eq!(run.await.unwrap(), Err(DbError::Stopped), "{server}");
    assert!(std::fs::read_to_string(&to).unwrap() == text && std::fs::read_dir(dir.path()).unwrap().count() == 1, "{server}");
}

/// P4's proof: 10,000 tables in one schema, and nothing takes long.
#[tokio::test(flavor = "multi_thread")]
async fn thousands_of_tables() {
    let Some(servers) = var("SKEIN_TEST_PG_SERVERS") else { return };
    let server = servers.split_whitespace().last().unwrap();
    drop(version(server).await);
    let c = made(server, "large", "create schema many; create schema \"other\"; create table public.orders (id int primary key)").await;
    let admin = owner(server, "large").await;
    // By the thousand: one transaction would hold more locks than the server has room for.
    for from in (0..10_000).step_by(1000) {
        let sql = format!("do $$ begin for i in {from}..{} loop execute format('create table many.table_%s (id int primary key, a text, b numeric)', lpad(i::text, 5, '0')); end loop; end $$", from + 999);
        admin.batch_execute(&sql).await.unwrap();
    }
    for sql in ["vacuum analyze pg_catalog.pg_class", "analyze pg_catalog.pg_attribute"] {
        admin.batch_execute(sql).await.unwrap();
    }

    let mut slow = Vec::new();
    macro_rules! timed {
        ($what:literal, $ask:expr) => {{
            let started = Instant::now();
            let r = $ask.await.unwrap();
            let took = started.elapsed();
            println!("10,000 tables, {}: {took:?}", $what);
            if took > Duration::from_millis(500) {
                slow.push(($what, took));
            }
            r
        }};
    }
    assert_eq!(timed!("the schemas", c.schemas()).len(), 5);
    let all = timed!("the schema's list", c.objects("many"));
    assert_eq!((all.items.len(), all.more), (10_000, false));
    let some = timed!("a search with too many answers", c.find("table_"));
    assert_eq!((some.items.len(), some.more), (200, true));
    assert_eq!(timed!("a search for one", c.find("many.table_09999")).items.len(), 1);
    let some = timed!("names in the schema", c.names(Some("many"), "table_0")).unwrap();
    assert_eq!((some.items.len(), some.more), (200, true));
    assert_eq!(timed!("names alone", c.names(None, "ord")).unwrap().items.len(), 1);
    assert_eq!(timed!("a table's columns", c.columns_of("many.table_05000")).unwrap().items.len(), 3);
    assert_eq!(timed!("a table's structure", c.structure("many", "table_05000")).indexes.len(), 1);
    assert_eq!(timed!("a schema's relations", c.relations("many", None)).alone, 10_000);
    assert!(timed!("a table's relations", c.relations("many", Some("table_05000"))).tables.is_empty());
    // Thousands that point to one (OCU-112): its rows wait for its own keys only.
    admin.batch_execute("create table public.hub (id int primary key, owner int references public.orders)").await.unwrap();
    for from in (0..5_000).step_by(1000) {
        let sql = format!("do $$ begin for i in {from}..{} loop execute format('alter table many.table_%s add foreign key (id) references public.hub', lpad(i::text, 5, '0')); end loop; end $$", from + 999);
        admin.batch_execute(&sql).await.unwrap();
    }
    admin.batch_execute("analyze pg_catalog.pg_constraint").await.unwrap();
    let started = Instant::now();
    assert_eq!(c.relations("public", Some("hub")).await.unwrap().found, 5_002);
    println!("5,000 tables that point to one, all around it: {:?}", started.elapsed());
    let keys = timed!("the keys of one that 5,000 point to", c.keys("public", "hub"));
    assert_eq!((keys.key.join(","), keys.links.len(), keys.links[0].name.as_str()), ("id".into(), 1, "orders"));
    let ask = Ask { schema: "many".into(), name: "table_05000".into(), ..Ask::default() };
    assert_eq!(timed!("a table's rows", c.page(&ask, 500)).key, ["id"]);
    assert!(slow.is_empty(), "too slow: {slow:?}");
}

/// A question that waits for a lock is given up, and the connection is free again.
#[tokio::test(flavor = "multi_thread")]
async fn a_locked_table_does_not_hold_the_tab() {
    let Some(servers) = var("SKEIN_TEST_PG_SERVERS") else { return };
    let server = servers.split_whitespace().next().unwrap();
    drop(version(server).await);
    let c = made(server, "locked", "create table t (id int); create view v as select id from t").await;
    let holder = owner(server, "locked").await;
    holder.batch_execute("begin; lock table t in access exclusive mode").await.unwrap();
    let e = c.structure("public", "v").await.unwrap_err();
    assert!(e.to_string().contains("lock"), "{e}");
    let started = Instant::now();
    assert_eq!(cells(&c.read("select 1", &[], 1).await.unwrap()), [["1"]]);
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    holder.batch_execute("rollback").await.unwrap();
    assert!(c.structure("public", "v").await.unwrap().query.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn logins_and_certificates() {
    let Some(l) = local() else { return };
    let connect = |user: &str, tls: Tls, password: Option<String>, pin: Option<String>| {
        let p = params("127.0.0.1", l.port, user, tls);
        async move { Postgres::connect(&p, Route::Direct, password.as_deref(), pin.as_deref()).await }
    };
    let good = || Some(l.password.clone());

    // An unknown certificate is asked about, then trusted by its fingerprint; another one is not.
    let DbError::Certificate { fingerprint, reason, changed: false } = failed(connect("skeintest", Tls::Require, good(), None).await) else { panic!("asked about") };
    assert!(reason.contains("self-signed"), "{reason}");
    let c = connect("skeintest", Tls::Require, good(), Some(fingerprint.clone())).await.unwrap();
    assert_eq!(c.encryption(), Encryption::Checked);
    assert_eq!(cells(&c.read("select ssl from pg_stat_ssl where pid = pg_backend_pid()", &[], 1).await.unwrap()), [["t"]]);
    let other = fingerprint.replace(['0', '1', '2', '3', '4'], "5");
    assert!(matches!(failed(connect("skeintest", Tls::Require, good(), Some(other)).await), DbError::Certificate { changed: true, .. }));
    // Stop goes over TLS as well.
    stopped(&Arc::new(c)).await;

    // "When offered": encrypted, and said to be unchecked. None: this server refuses.
    assert_eq!(connect("skeintest", Tls::Prefer, good(), None).await.unwrap().encryption(), Encryption::Unchecked);
    assert!(matches!(failed(connect("skeintest", Tls::Off, good(), None).await), DbError::Other { .. }));

    // A wrong password and none are asked for again; md5 works.
    assert!(matches!(failed(connect("skeintest", Tls::Prefer, Some("wrong".into()), None).await), DbError::Login { .. }));
    assert!(matches!(failed(connect("skeintest", Tls::Prefer, None, None).await), DbError::Login { .. }));
    assert_eq!(connect("md5user", Tls::Off, good(), None).await.unwrap().encryption(), Encryption::None);
    assert!(matches!(failed(connect("md5user", Tls::Off, Some("wrong".into()), None).await), DbError::Login { .. }));

    // Nothing listens there.
    let p = params("127.0.0.1", 1, "a", Tls::Off);
    assert!(failed(Postgres::connect(&p, Route::Direct, None, None).await).to_string().contains("127.0.0.1:1"));
}

/// Stop ends a long statement, and the next one is not hit by it.
async fn stopped(c: &Arc<Postgres>) {
    c.stop().await.unwrap(); // nothing runs: nothing happens
    for sql in ["select pg_sleep(60)", "do $$ begin perform pg_sleep(60); end $$"] {
        let started = Instant::now();
        let run = {
            let c = c.clone();
            tokio::spawn(async move { c.read(sql, &[], 10).await })
        };
        tokio::time::sleep(Duration::from_millis(700)).await;
        c.stop().await.unwrap();
        assert_eq!(run.await.unwrap(), Err(DbError::Stopped), "{sql}");
        assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
        assert_eq!(cells(&c.read("select 1", &[], 10).await.unwrap()), [["1"]]);
    }
    // Pressed just as statements end: each answers with its rows or as stopped, never another way.
    for i in 0..30u64 {
        let run = {
            let c = c.clone();
            tokio::spawn(async move { c.read("select pg_sleep(0.02)", &[], 10).await })
        };
        tokio::time::sleep(Duration::from_millis(i)).await;
        c.stop().await.unwrap();
        let r = run.await.unwrap();
        assert!(matches!(r, Ok(_) | Err(DbError::Stopped)), "{r:?}");
        assert_eq!(cells(&c.read("select 1", &[], 10).await.unwrap()), [["1"]], "after {i} ms");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_dropped_half_way_and_a_connection_that_ends() {
    let Some(l) = local() else { return };
    let p = params("127.0.0.1", l.port, "skeintest", Tls::Prefer);
    let c = Postgres::connect(&p, Route::Direct, Some(&l.password), None).await.unwrap();

    // Dropped while it runs: the next one starts in a transaction of its own.
    assert!(tokio::time::timeout(Duration::from_millis(300), c.read("select pg_sleep(1)", &[], 10)).await.is_err());
    assert_eq!(cells(&c.read("show transaction_read_only", &[], 10).await.unwrap()), [["on"]]);
    // Nothing is left open behind a finished one.
    let watch = Postgres::connect(&p, Route::Direct, Some(&l.password), None).await.unwrap();
    let pid = cells(&c.read("select pg_backend_pid()", &[], 1).await.unwrap())[0][0].to_string();
    let state = watch.read("select state from pg_stat_activity where pid = $1", &[Some(pid.clone())], 1).await.unwrap();
    assert_eq!(cells(&state), [["idle"]]);

    // The server ends it: said so, now and afterwards.
    watch.read("select pg_terminate_backend($1)", &[Some(pid)], 1).await.unwrap();
    for _ in 0..2 {
        let e = c.read("select 1", &[], 1).await.unwrap_err();
        assert!(matches!(e, DbError::Ended { .. }), "{e:?}");
    }
    assert!(c.ended().is_some());
    assert!(watch.ended().is_none());
}

/// The sshd's host in a config of its own, and Skein's connection to it.
fn master(dir: &Path) -> Option<(Master, Server)> {
    let v = var("SKEIN_TEST_SSHD")?;
    let p: Vec<&str> = v.splitn(4, ':').collect();
    let config = dir.join("ssh_config");
    std::fs::write(
        &config,
        format!(
            "Host pgtest\n  HostName {}\n  Port {}\n  User {}\n  StrictHostKeyChecking no\n  UserKnownHostsFile {}\n  PreferredAuthentications password\n  PubkeyAuthentication no\n",
            p[0],
            p[1],
            p[2],
            dir.join("known_hosts").display()
        ),
    )
    .unwrap();
    let password = p[3].to_string();
    let server = Server::start(dir, Arc::new(move |r: Request| (r.kind == Kind::Password).then(|| password.clone()))).unwrap();
    let env = vec![
        ("SSH_ASKPASS".to_string(), env!("CARGO_BIN_EXE_skein-askpass").to_string()),
        ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
        ("DISPLAY".into(), ":0".into()),
        (skein::askpass::ENV_SOCKET.into(), server.socket.display().to_string()),
        (skein::askpass::ENV_TOKEN.into(), "t0ken".into()),
    ];
    let mut m = Master::start("pgtest", &dir.join("m"), Some(&config), &env, Login::Asked).unwrap();
    m.wait_ready(Duration::from_secs(30), &|| false).expect("the ssh connection comes up");
    Some((m, server))
}

#[tokio::test(flavor = "multi_thread")]
async fn through_an_ssh_host() {
    let Some(l) = local() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let Some((mut m, _askpass)) = master(tmp.path()) else { return };
    let route = Route::Ssh { host: "pgtest".into(), sock: m.sock.clone() };
    let p = params("127.0.0.1", l.port, "skeintest", Tls::Prefer);

    // The server as the ssh host sees it; Stop on a second channel of the same login.
    let c = Arc::new(Postgres::connect(&p, route.clone(), Some(&l.password), None).await.unwrap());
    let big = c.read("select repeat('x', 1000) from generate_series(1, 5000)", &[], 5000).await.unwrap();
    assert_eq!(big.rows.len(), 5000);
    stopped(&c).await;

    // Its Unix socket, where the ssh user logs in with no password.
    let here = tmp.path().join("pg");
    m.forward_socket(&here, &format!("{}/.s.PGSQL.{}", l.sockets.display(), l.port)).unwrap();
    let p2 = params(l.sockets.to_str().unwrap(), l.port, "skeintest", Tls::Prefer);
    let s = Arc::new(Postgres::connect(&p2, Route::Socket(here), None, None).await.unwrap());
    assert_eq!(cells(&s.read("select current_user", &[], 1).await.unwrap()), [["skeintest"]]);
    stopped(&s).await;
    assert!(m.forward_socket(&tmp.path().join("x"), "relative").is_err());

    // No server at that port: an error, soon.
    let started = Instant::now();
    let e = failed(Postgres::connect(&params("127.0.0.1", 1, "a", Tls::Off), route.clone(), None, None).await);
    assert!(e.to_string().to_lowercase().contains("refused"), "says why: {e}");
    assert!(started.elapsed() < Duration::from_secs(10));

    // The ssh connection goes: the database's ends with it, and no new one is made past the master.
    m.stop();
    let e = c.read("select 1", &[], 1).await.unwrap_err();
    assert!(matches!(e, DbError::Ended { .. }), "{e:?}");
    let e = failed(Postgres::connect(&p, route, Some(&l.password), None).await);
    assert_eq!(e.to_string(), "the ssh connection to pgtest is not up");
}
