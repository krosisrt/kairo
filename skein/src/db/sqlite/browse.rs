//! What a SQLite file holds (SKEIN-68, docs/postgres/PROPOSAL.md §8, P5), from SQLite's own
//! `pragma_…` tables. There are no row counts: SQLite keeps none, and counting reads the whole table.
//!
//! A table is paged by its `rowid`: every ordinary table has one, no two rows share it, and it is
//! never NULL, which a SQLite primary key may be. A `WITHOUT ROWID` table is paged by its primary
//! key, there never NULL. A view or a virtual table has neither, and no order.

use super::{error, prepare, rows, DbError, Sqlite};
use crate::db::browse::{around, begins, in_filter, most_related, page_sql, quoted, Ask, Index, KeyLink, Keys, Kind, Link, Name, NameKind, Named, Names, Object, Objects, Page, Related, RelatedColumn, Relations, Schema, Start, Structure, TableColumn, MAX_FOUND, MAX_KEY_TEXT, MAX_OBJECTS};
use crate::db::shape::Dialect;
use rusqlite::types::Value;
use rusqlite::{Connection, Row, ToSql};
use std::collections::{hash_map::Entry, HashMap, HashSet};

// A value in SQL here is `?1`, never `$1`: to SQLite that is a name, numbered by where it first stands.

/// The user's own tables and views: not SQLite's, nor those a virtual table keeps its data in.
const LISTED: &str = "l.type in ('table', 'view', 'virtual') and l.name not like 'sqlite\\_%' escape '\\'";

fn all<T>(c: &Connection, sql: &str, values: &[&dyn ToSql], f: impl FnMut(&Row<'_>) -> rusqlite::Result<T>) -> Result<Vec<T>, DbError> {
    let mut s = prepare(c, sql)?;
    let found = s.query_map(values, f).map_err(|e| error(e, sql))?;
    found.collect::<rusqlite::Result<_>>().map_err(|e| error(e, sql))
}

fn kind(t: &str) -> Kind {
    match t {
        "view" => Kind::View,
        "virtual" => Kind::Virtual,
        _ => Kind::Table,
    }
}

/// A name as it must stand in SQL: in quotes when SQLite would not take it bare.
fn ident(name: &str) -> String {
    let plain = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    // SAFETY: the text and its length are of the same live string; SQLite only reads it.
    let keyword = || unsafe { rusqlite::ffi::sqlite3_keyword_check(name.as_ptr().cast(), name.len() as i32) } != 0;
    if plain && !keyword() {
        name.into()
    } else {
        quoted(name)
    }
}

/// The names in `main."Order Lines"`, `[a].b`, without their quotes.
fn path(sql: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut it = sql.chars().peekable();
    while let Some(c) = it.next() {
        let close = match c {
            '"' | '`' => c,
            '[' => ']',
            '.' => {
                out.push(String::new());
                continue;
            }
            _ => {
                out.last_mut().unwrap().push(c);
                continue;
            }
        };
        while let Some(c) = it.next() {
            if c != close {
                out.last_mut().unwrap().push(c);
            } else if close != ']' && it.peek() == Some(&close) {
                it.next();
                out.last_mut().unwrap().push(close);
            } else {
                break;
            }
        }
    }
    out
}

fn schemas(c: &Connection) -> Result<Vec<Schema>, DbError> {
    let sql = format!("select d.name from pragma_database_list d where d.name <> 'temp' or exists (select 1 from pragma_table_list l where l.schema = 'temp' and {LISTED}) order by d.seq");
    all(c, &sql, &[], |r| {
        let name: String = r.get(0)?;
        Ok(Schema { system: false, first: name == "main", name })
    })
}

fn listed(c: &Connection, which: &str, values: &[&dyn ToSql], limit: usize) -> Result<Objects, DbError> {
    let sql = format!("select l.schema, l.name, l.type from pragma_table_list l where {LISTED} and {which} limit {}", limit + 1);
    let mut items = all(c, &sql, values, |r| Ok(Object { schema: r.get(0)?, name: r.get(1)?, kind: kind(&r.get::<_, String>(2)?), partition: false, rows: None }))?;
    let more = items.len() > limit;
    items.truncate(limit);
    Ok(Objects { items, more })
}

/// What a page needs to know of its table.
struct Table {
    kind: Kind,
    without_rowid: bool,
    columns: Vec<TableColumn>,
    /// The primary key's columns, in its order.
    key: Vec<String>,
}

fn table(c: &Connection, schema: &str, name: &str) -> Result<Table, DbError> {
    let found = all(c, "select type, wr from pragma_table_list where schema = ?1 and name = ?2", &[&schema, &name], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?;
    let Some((t, without_rowid)) = found.into_iter().next() else { return Err(DbError::other(format!("there is no {schema}.{name} any more"))) };
    // `hidden` 1: a virtual table's own; 2 and 3: generated, computed or kept.
    let mut key = Vec::new();
    let columns = all(c, "select name, type, \"notnull\", dflt_value, pk, hidden from pragma_table_xinfo(?1, ?2) where hidden <> 1 order by cid", &[&name, &schema], |r| {
        let (name, type_name, pk): (String, String, i64) = (r.get(0)?, r.get(1)?, r.get(4)?);
        if pk > 0 {
            key.push((pk, name.clone()));
        }
        // An INTEGER PRIMARY KEY is the rowid, and in a WITHOUT ROWID table the key is never NULL.
        let never = r.get::<_, bool>(2)? || (pk > 0 && (without_rowid || type_name.eq_ignore_ascii_case("integer")));
        let default = match r.get::<_, i64>(5)? {
            2 => Some("generated".into()),
            3 => Some("generated, stored".into()),
            _ => r.get(3)?,
        };
        Ok(TableColumn { name, type_name, nullable: !never, key: pk > 0, default, comment: None })
    })?;
    key.sort();
    Ok(Table { kind: kind(&t), without_rowid, columns, key: key.into_iter().map(|(_, n)| n).collect() })
}

impl Table {
    /// The columns its pages go by, and how that order is called; none: it has no order.
    fn order(&self) -> (Vec<String>, Vec<String>) {
        if self.kind != Kind::Table {
            return (vec![], vec![]);
        }
        if self.without_rowid {
            return (self.key.clone(), self.key.clone());
        }
        // A column of the user's may take one of its names.
        let Some(rowid) = ["rowid", "_rowid_", "oid"].into_iter().find(|n| !self.columns.iter().any(|c| c.name.eq_ignore_ascii_case(n))) else { return (vec![], vec![]) };
        let is_rowid = |k: &String| self.columns.iter().any(|c| &c.name == k && c.type_name.eq_ignore_ascii_case("integer"));
        let called = match self.key.as_slice() {
            [k] if is_rowid(k) => k.clone(),
            _ => rowid.to_string(),
        };
        (vec![rowid.into()], vec![called])
    }
}

/// A key's value on its way to the tab and back: its type goes with it, since `7` and `'7'` are
/// two values.
fn sent(v: &Value) -> String {
    match v {
        Value::Null => "n".into(),
        Value::Integer(n) => format!("i{n}"),
        Value::Real(f) => format!("r{f:?}"),
        Value::Text(t) => format!("t{t}"),
        Value::Blob(b) => b.iter().fold("b".to_string(), |s, x| s + &format!("{x:02x}")),
    }
}

/// The same as SQL: a literal, which keeps the type where a bound text would not.
fn literal(sent: &str) -> Option<String> {
    let rest = sent.get(1..)?;
    match sent.as_bytes()[0] {
        b'i' => rest.parse::<i64>().ok().map(|n| if n == i64::MIN { "(-9223372036854775807 - 1)".into() } else { n.to_string() }),
        b'r' => rest.parse::<f64>().ok().map(|f| if f.is_infinite() { if f > 0.0 { "9e999" } else { "-9e999" }.into() } else { format!("{f:?}") }),
        // A NUL would end the statement there.
        b't' if !rest.contains('\0') => Some(format!("'{}'", rest.replace('\'', "''"))),
        b't' => Some(format!("cast(x'{}' as text)", rest.bytes().map(|b| format!("{b:02x}")).collect::<String>())),
        b'b' if rest.bytes().all(|b| b.is_ascii_hexdigit()) && rest.len() % 2 == 0 => Some(format!("x'{rest}'")),
        _ => None,
    }
}

/// The statement for all of a table's rows, filtered and ordered as its pages are.
pub(super) fn all_rows(c: &Connection, ask: &Ask) -> Result<String, DbError> {
    let (by, _) = table(c, &ask.schema, &ask.name)?.order();
    page_sql(ask, Dialect::Sqlite, "*", &by, None, None)
}

fn page(c: &Connection, ask: &Ask, size: usize) -> Result<Page, DbError> {
    let (by, key) = table(c, &ask.schema, &ask.name)?.order();
    let after = match &ask.start {
        Start::After(v) => {
            let v = v.iter().map(|v| literal(v)).collect::<Option<Vec<_>>>().filter(|v| v.len() == by.len() && !v.is_empty());
            Some(v.ok_or_else(|| DbError::other("the table has changed: start from its first page"))?)
        }
        _ => None,
    };
    // Only the key's own order goes on after a row; any other goes by its number.
    let hidden = if ask.shape.sort.is_some() || ask.shape.count.is_some() { 0 } else { by.len() };
    let first: String = by[..hidden].iter().map(|k| quoted(k) + ", ").collect();
    let sql = page_sql(ask, Dialect::Sqlite, &format!("{first}*"), &by, after.as_deref(), Some(size))?;
    let (rows, last) = rows(c, &sql, &[], hidden, size).map_err(|e| match e {
        DbError::Statement(mut r) => {
            r.place = in_filter(&ask.filter, r.place);
            DbError::Statement(r)
        }
        e => e,
    })?;
    let next = rows.more.then(|| match hidden {
        0 => Start::Skip(rows.rows.len() as u64 + if let Start::Skip(n) = ask.start { n } else { 0 }),
        _ => Start::After(last.iter().map(sent).collect()),
    });
    Ok(Page { rows, key, next })
}

fn structure(c: &Connection, schema: &str, name: &str) -> Result<Structure, DbError> {
    let t = table(c, schema, name)?;
    let made = format!("{}.sqlite_schema", quoted(schema));
    let query = all(c, &format!("select sql from {made} where name = ?1 and type in ('table', 'view')"), &[&name], |r| r.get(0))?.into_iter().next().flatten();
    let of: [&dyn ToSql; 2] = [&name, &schema];
    let indexes = all(
        c,
        &format!(
            "select i.name, i.\"unique\", i.origin,
               coalesce((select sql from {made} s where s.type = 'index' and s.name = i.name),
                        'automatic (' || (select group_concat(name, ', ') from (select coalesce(k.name, 'an expression') as name from pragma_index_info(i.name, ?2) k order by k.seqno)) || ')')
             from pragma_index_list(?1, ?2) i order by i.origin <> 'pk', i.name"
        ),
        &of,
        |r| Ok(Index { name: r.get(0)?, unique: r.get(1)?, primary: r.get::<_, String>(2)? == "pk", definition: r.get::<_, Option<String>>(3)?.unwrap_or_default(), valid: true }),
    )?;
    // A foreign key is a row for each of its columns; without the other's columns it means its key.
    const KEYS: &str = "(select group_concat(\"from\", ', ') from (select \"from\" from pragma_foreign_key_list(l.name, l.schema) k where k.id = f.id order by k.seq)) as here,
        (select group_concat(\"to\", ', ') from (select \"to\" from pragma_foreign_key_list(l.name, l.schema) k where k.id = f.id order by k.seq)) as there";
    let key = |r: &Row<'_>, name: String| -> rusqlite::Result<Named> {
        let (to, delete, update): (String, String, String) = (r.get(1)?, r.get(2)?, r.get(3)?);
        let there = r.get::<_, Option<String>>(5)?.map(|t| format!("({t})")).unwrap_or_default();
        let mut definition = format!("FOREIGN KEY ({}) REFERENCES {}{there}", r.get::<_, String>(4)?, ident(&to));
        for (when, what) in [("DELETE", delete), ("UPDATE", update)] {
            if what != "NO ACTION" {
                definition += &format!(" ON {when} {what}");
            }
        }
        Ok(Named { name, definition })
    };
    let from = format!("select l.name, f.\"table\", f.on_delete, f.on_update, {KEYS} from pragma_table_list l, pragma_foreign_key_list(l.name, l.schema) f where l.schema = ?2 and l.type = 'table' and f.seq = 0");
    let constraints = all(c, &format!("{from} and l.name = ?1 order by f.id"), &of, |r| key(r, "foreign key".into()))?;
    let referenced_by = all(c, &format!("{from} and f.\"table\" = ?1 collate nocase order by l.name, f.id"), &of, |r| key(r, r.get(0)?))?;
    Ok(Structure { kind: t.kind, rows: None, comment: None, columns: t.columns, indexes, constraints, referenced_by, partitioned_by: None, partitions: vec![], more_partitions: false, query })
}

/// A foreign key as SQLite tells it: a row for each of its columns.
struct Key {
    from: usize,
    to: usize,
    columns: Vec<String>,
    /// None: the other's primary key.
    there: Vec<Option<String>>,
}

/// A table's unique indexes, by their first column in lower case: the others of each.
type UniqueColumns = HashMap<String, Vec<Vec<String>>>;

/// Read once for all of a table's foreign keys: one with thousands of both would be read for each.
fn unique_columns(c: &Connection, schema: &str, table: &str) -> Result<UniqueColumns, DbError> {
    let rows = all(
        c,
        "select i.seq, k.name from pragma_index_list(?1, ?2) i, pragma_index_info(i.name, ?2) k where i.\"unique\" and not i.partial order by i.seq, k.seqno",
        &[&table, &schema],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)),
    )?;
    let mut out = UniqueColumns::new();
    for index in rows.chunk_by(|a, b| a.0 == b.0) {
        // An index of an expression says nothing about its columns.
        let Some(mut columns) = index.iter().map(|(_, c)| c.clone()).collect::<Option<Vec<_>>>() else { continue };
        let first = columns.remove(0).to_ascii_lowercase();
        out.entry(first).or_default().push(columns);
    }
    Ok(out)
}

/// A table's primary key and its own foreign keys, up to [`MAX_KEY_TEXT`] of them.
fn keys(c: &Connection, schema: &str, name: &str) -> Result<Keys, DbError> {
    let key = table(c, schema, name)?.key;
    let rows = all(
        c,
        "select id, \"table\", \"from\", \"to\" from pragma_foreign_key_list(?1, ?2) order by id, seq",
        &[&name, &schema],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?)),
    )?;
    if rows.is_empty() {
        return Ok(Keys { key, links: vec![] });
    }
    // Listed once: SQLite goes through all of them for each name asked.
    let tables = all(c, "select name from pragma_table_list where schema = ?1 and type = 'table'", &[&schema], |r| r.get::<_, String>(0))?;
    let tables: HashMap<String, String> = tables.into_iter().map(|t| (t.to_ascii_lowercase(), t)).collect();
    // Each other table's primary key, read once.
    let mut primary: HashMap<&str, Vec<String>> = HashMap::new();
    let (mut links, mut text) = (Vec::new(), 0);
    for of in rows.chunk_by(|a, b| a.0 == b.0) {
        // SQLite takes a key to a table there is not: it leads nowhere. The name is the other table's own, in its case.
        let Some(to) = tables.get(&of[0].1.to_ascii_lowercase()) else { continue };
        // Without the other's columns it means its primary key.
        let theirs: &[String] = if of.iter().all(|r| r.3.is_some()) {
            &[]
        } else {
            match primary.entry(to.as_str()) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => e.insert(all(c, "select name from pragma_table_xinfo(?1, ?2) where pk > 0 order by pk", &[to, &schema], |r| r.get::<_, String>(0))?),
            }
        };
        let to_columns: Vec<&str> = of.iter().enumerate().map(|(i, r)| r.3.as_deref().or_else(|| theirs.get(i).map(String::as_str)).unwrap_or_default()).collect();
        text += schema.len() + to.len() + of.iter().map(|r| r.2.len()).sum::<usize>() + to_columns.iter().map(|t| t.len()).sum::<usize>();
        // A record is whole without the rest.
        if text > MAX_KEY_TEXT {
            break;
        }
        links.push(KeyLink {
            columns: of.iter().map(|r| r.2.clone()).collect(),
            schema: schema.into(),
            name: to.clone(),
            kind: Kind::Table,
            to_columns: to_columns.into_iter().map(String::from).collect(),
        });
    }
    Ok(Keys { key, links })
}

/// A foreign key stays in its schema, and SQLite keeps no name for it.
fn relations(c: &Connection, schema: &str, name: Option<&str>) -> Result<Relations, DbError> {
    let tables = all(c, "select l.name from pragma_table_list l where l.schema = ?1 and l.type = 'table' and l.name not like 'sqlite\\_%' escape '\\' order by l.name", &[&schema], |r| r.get::<_, String>(0))?;
    let at: HashMap<String, usize> = tables.iter().enumerate().map(|(i, t)| (t.to_ascii_lowercase(), i)).collect();
    let centre = match name {
        Some(n) => Some(*at.get(&n.to_ascii_lowercase()).ok_or_else(|| DbError::other(format!("there is no {schema}.{n} any more")))?),
        None => None,
    };
    let mut keys: Vec<Key> = Vec::new();
    let mut foreign: HashSet<(usize, String)> = HashSet::new();
    let rows = all(
        c,
        "select l.name, f.id, f.\"table\", f.\"from\", f.\"to\" from pragma_table_list l, pragma_foreign_key_list(l.name, l.schema) f where l.schema = ?1 and l.type = 'table' order by l.name, f.id, f.seq",
        &[&schema],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?)),
    )?;
    let mut last = None;
    for (from, id, to, column, there) in rows {
        let Some(&here) = at.get(&from.to_ascii_lowercase()) else { continue };
        foreign.insert((here, column.to_ascii_lowercase()));
        // SQLite takes a key to a table there is not.
        let Some(&other) = at.get(&to.to_ascii_lowercase()) else { continue };
        if last != Some((here, id)) {
            keys.push(Key { from: here, to: other, columns: vec![], there: vec![] });
            last = Some((here, id));
        }
        let k = keys.last_mut().unwrap();
        k.columns.push(column);
        k.there.push(there);
    }
    let ends = |keys: &[Key]| keys.iter().map(|k| (k.from, k.to)).collect::<Vec<_>>();
    if let Some(centre) = centre {
        let near = around(&ends(&keys), centre);
        keys.retain(|k| near.contains(&k.from) && near.contains(&k.to));
    }
    let (shown, found) = most_related(&ends(&keys), centre);
    let alone = if name.is_none() { tables.len() - found } else { 0 };
    let place: HashMap<usize, usize> = shown.iter().enumerate().map(|(i, t)| (*t, i)).collect();
    let made = shown.iter().map(|t| table(c, schema, &tables[*t])).collect::<Result<Vec<_>, _>>()?;
    let mut links = Vec::new();
    let mut unique_in: HashMap<usize, UniqueColumns> = HashMap::new();
    let mut text = 0;
    for k in keys {
        let (Some(&from), Some(&to)) = (place.get(&k.from), place.get(&k.to)) else { continue };
        let is = |a: &str| k.columns.iter().any(|b| a.eq_ignore_ascii_case(b));
        // An INTEGER PRIMARY KEY has no index of its own.
        let mut unique = !made[from].key.is_empty() && made[from].key.iter().all(|c| is(c));
        if !unique {
            let indexes = match unique_in.entry(k.from) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => e.insert(unique_columns(c, schema, &tables[k.from])?),
            };
            unique = k.columns.iter().filter_map(|c| indexes.get(&c.to_ascii_lowercase())).flatten().any(|rest| rest.iter().all(|c| is(c)));
        }
        let optional = made[from].columns.iter().any(|c| c.nullable && is(&c.name));
        text += k.there.iter().enumerate().map(|(i, t)| t.as_ref().or_else(|| made[to].key.get(i)).map_or(0, String::len)).sum::<usize>();
        if text > MAX_KEY_TEXT {
            return Err(DbError::other("the foreign keys here are too many, or their names too long, to be drawn"));
        }
        let to_columns = k.there.iter().enumerate().map(|(i, t)| t.clone().or_else(|| made[to].key.get(i).cloned()).unwrap_or_default()).collect();
        links.push(Link { name: String::new(), from, to, from_columns: k.columns, to_columns, unique, optional });
    }
    let tables = shown
        .iter()
        .zip(made)
        .map(|(t, m)| Related {
            schema: schema.into(),
            name: tables[*t].clone(),
            kind: m.kind,
            columns: m.columns.into_iter().map(|c| RelatedColumn { foreign: foreign.contains(&(*t, c.name.to_ascii_lowercase())), name: c.name, type_name: c.type_name, key: c.key }).collect(),
        })
        .collect();
    Ok(Relations { tables, links, found, alone })
}

fn names(c: &Connection, schema: Option<&str>, prefix: &str) -> Result<Names, DbError> {
    let (begins, schema) = (begins(prefix), schema.and_then(|s| path(s).pop()));
    let which = "l.name like ?1 escape '\\' and (?2 is null or l.schema = ?2 collate nocase) order by l.schema <> 'main', l.name";
    let found = listed(c, which, &[&begins, &schema], MAX_FOUND)?;
    let mut items: Vec<Name> = found
        .items
        .into_iter()
        .map(|o| Name { sql: ident(&o.name), kind: if o.kind == Kind::View { NameKind::View } else { NameKind::Table }, detail: o.schema, name: o.name })
        .collect();
    if schema.is_none() {
        let typed = prefix.to_lowercase();
        items.extend(schemas(c)?.into_iter().filter(|s| s.name.to_lowercase().starts_with(&typed)).map(|s| Name { sql: ident(&s.name), kind: NameKind::Schema, detail: String::new(), name: s.name }));
    }
    Ok(Names { items, more: found.more })
}

fn columns_of(c: &Connection, table: &str) -> Result<Names, DbError> {
    let mut path = path(table);
    let (Some(name), schema) = (path.pop(), path.pop()) else { return Ok(Names::default()) };
    let items = all(c, "select name, type from pragma_table_xinfo(?1, ?2) where hidden <> 1 order by cid", &[&name, &schema], |r| {
        let name: String = r.get(0)?;
        Ok(Name { sql: ident(&name), name, kind: NameKind::Column, detail: r.get::<_, String>(1)?.to_lowercase() })
    });
    match items {
        Ok(items) => Ok(Names { items, more: false }),
        // Half a name, or a schema there is not.
        Err(DbError::Statement(_)) => Ok(Names::default()),
        Err(e) => Err(e),
    }
}

impl Sqlite {
    /// The file (`main`), what is attached to it, and `temp` once it holds something.
    pub async fn schemas(&self) -> Result<Vec<Schema>, DbError> {
        self.on(schemas).await
    }

    pub async fn objects(&self, schema: &str) -> Result<Objects, DbError> {
        let schema = schema.to_string();
        self.on(move |c| listed(c, "l.schema = ?1 order by l.name collate nocase", &[&schema], MAX_OBJECTS)).await
    }

    pub async fn find(&self, text: &str) -> Result<Objects, DbError> {
        let text = text.trim().to_ascii_lowercase();
        self.on(move |c| {
            let (schema, name) = text.split_once('.').unwrap_or(("", &text));
            let which = "instr(lower(l.name), ?1) > 0 and instr(lower(l.schema), ?2) > 0 order by instr(lower(l.name), ?1) > 1, l.name collate nocase, l.schema";
            listed(c, which, &[&name, &schema], MAX_FOUND)
        })
        .await
    }

    pub async fn structure(&self, schema: &str, name: &str) -> Result<Structure, DbError> {
        let (schema, name) = (schema.to_string(), name.to_string());
        self.on(move |c| structure(c, &schema, &name)).await
    }

    pub async fn keys(&self, schema: &str, name: &str) -> Result<Keys, DbError> {
        let (schema, name) = (schema.to_string(), name.to_string());
        self.on(move |c| keys(c, &schema, &name)).await
    }

    pub async fn relations(&self, schema: &str, name: Option<&str>) -> Result<Relations, DbError> {
        let (schema, name) = (schema.to_string(), name.map(String::from));
        self.on(move |c| relations(c, &schema, name.as_deref())).await
    }

    pub async fn page(&self, ask: &Ask, size: usize) -> Result<Page, DbError> {
        let ask = ask.clone();
        self.on(move |c| page(c, &ask, size)).await
    }

    pub async fn names(&self, schema: Option<&str>, prefix: &str) -> Result<Option<Names>, DbError> {
        let (schema, prefix) = (schema.map(String::from), prefix.to_string());
        self.at_once(move |c| names(c, schema.as_deref(), &prefix)).await
    }

    pub async fn columns_of(&self, table: &str) -> Result<Option<Names>, DbError> {
        let table = table.to_string();
        self.at_once(move |c| columns_of(c, &table)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_as_sqlite_needs_them() {
        assert_eq!([ident("orders"), ident("Order Lines"), ident("select"), ident("a\"b"), ident("1a"), ident("é")], ["orders", "\"Order Lines\"", "\"select\"", "\"a\"\"b\"", "\"1a\"", "\"é\""]);
        assert_eq!(path("main.\"a.\"\"b\""), ["main", "a.\"b"]);
        assert_eq!(path("[x y].`z``w`"), ["x y", "z`w"]);
        assert_eq!(path("orders"), ["orders"]);
    }

    #[test]
    fn a_key_keeps_its_type_on_its_way() {
        for (v, l) in [
            (Value::Integer(-7), "-7"),
            (Value::Text("7".into()), "'7'"),
            (Value::Text("it's".into()), "'it''s'"),
            (Value::Real(2.0), "2.0"),
            (Value::Blob(vec![0, 255]), "x'00ff'"),
            (Value::Text("a\0b".into()), "cast(x'610062' as text)"),
        ] {
            assert_eq!(literal(&sent(&v)).as_deref(), Some(l));
        }
        for bad in ["", "n", "ix", "b0", "bzz", "7", "é"] {
            assert_eq!(literal(bad), None, "{bad}");
        }
    }
}
