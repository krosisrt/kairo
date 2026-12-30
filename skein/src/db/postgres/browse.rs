//! What a PostgreSQL database holds, from `pg_catalog` (SKEIN-68, docs/postgres/PROPOSAL.md §3).
//!
//! Each question is one trip to the server, and a table's structure is one trip for all of it
//! (the questions go together): through a far ssh host a trip is what costs. Every function and
//! table is named with its schema, so nothing the user made stands in for it. Row counts are the
//! planner's estimates (`reltuples`): counting would read whole tables.

use super::{DbError, Postgres};
use crate::db::browse::{begins, full, in_filter, most_related, page_sql, Ask, Index, KeyLink, Keys, Kind, Link, Name, NameKind, Named, Names, Object, Objects, Page, Related, RelatedColumn, Relations, Schema, Start, Structure, TableColumn, MAX_FOUND, MAX_OBJECTS};
use crate::db::shape::Dialect;
use futures_util::future::{try_join, try_join3};
use std::collections::HashMap;
use std::future::Future;
use std::time::Duration;
use tokio_postgres::types::{ToSql, Type};
use tokio_postgres::Row;

/// The catalog answers at once, unless something holds a lock on what is asked.
const ASK_SECS: u64 = 20;

/// Tables and views, with the planner's estimate of their rows (-1: never analysed).
const KINDS: &str = "c.relkind in ('r', 'p', 'v', 'm', 'f')";
const ESTIMATE: &str = "case when c.relkind <> 'v' and c.reltuples >= 0 then c.reltuples::pg_catalog.int8 end";
/// A name in lower case, past ASCII too: a `name` has the C collation.
const LOWER: &str = "pg_catalog.lower(c.relname::pg_catalog.text collate \"default\")";

const SCHEMAS: &str = "
select n.nspname::pg_catalog.text, n.nspname in ('pg_catalog', 'information_schema'), n.nspname = pg_catalog.current_schema()
from pg_catalog.pg_namespace n
where n.nspname !~ '^pg_(toast|temp_)'
order by 2, 1";

const COLUMNS: &str = "
select a.attname::pg_catalog.text, pg_catalog.format_type(a.atttypid, a.atttypmod), not a.attnotnull,
  case when a.attidentity <> '' then 'identity'
       when a.attgenerated <> '' then 'generated: ' || pg_catalog.pg_get_expr(d.adbin, d.adrelid)
       else pg_catalog.pg_get_expr(d.adbin, d.adrelid) end,
  pg_catalog.col_description(a.attrelid, a.attnum),
  exists (select 1 from pg_catalog.pg_index i where i.indrelid = a.attrelid and i.indisprimary
          and a.attnum = any ((i.indkey::pg_catalog.int2[])[0:i.indnkeyatts - 1]))
from pg_catalog.pg_attribute a
left join pg_catalog.pg_attrdef d on d.adrelid = a.attrelid and d.adnum = a.attnum
where a.attrelid = pg_catalog.to_regclass($1) and a.attnum > 0 and not a.attisdropped
order by a.attnum";

const INDEXES: &str = "
select c.relname::pg_catalog.text, pg_catalog.pg_get_indexdef(i.indexrelid), i.indisprimary, i.indisunique, i.indisvalid
from pg_catalog.pg_index i join pg_catalog.pg_class c on c.oid = i.indexrelid
where i.indrelid = pg_catalog.to_regclass($1)
order by not i.indisprimary, c.relname";

/// NOT NULL is said with the columns (a constraint of its own since PostgreSQL 18).
const CONSTRAINTS: &str = "
select k.conname::pg_catalog.text, pg_catalog.pg_get_constraintdef(k.oid, true)
from pg_catalog.pg_constraint k
where k.conrelid = pg_catalog.to_regclass($1) and k.contype in ('p', 'u', 'f', 'c', 'x')
order by pg_catalog.array_position(array['p', 'u', 'f', 'c', 'x'], k.contype::pg_catalog.text), k.conname";

const REFERENCED: &str = "
select k.conrelid::pg_catalog.regclass::pg_catalog.text, pg_catalog.pg_get_constraintdef(k.oid, true)
from pg_catalog.pg_constraint k
where k.confrelid = pg_catalog.to_regclass($1) and k.contype = 'f' and k.conparentid = 0
order by 1, k.conname";

/// Foreign keys, each with its two tables and what is needed to draw it. A partition's copies of its
/// table's keys are left out (`conparentid`).
const LINKS: &str = "
select k.conname::pg_catalog.text, k.conrelid, k.confrelid,
  array(select a.attname::pg_catalog.text from pg_catalog.unnest(k.conkey) with ordinality x(num, pos)
        join pg_catalog.pg_attribute a on a.attrelid = k.conrelid and a.attnum = x.num order by x.pos),
  array(select a.attname::pg_catalog.text from pg_catalog.unnest(k.confkey) with ordinality x(num, pos)
        join pg_catalog.pg_attribute a on a.attrelid = k.confrelid and a.attnum = x.num order by x.pos),
  exists (select 1 from pg_catalog.pg_index i where i.indrelid = k.conrelid and i.indisunique and i.indisvalid
          and i.indpred is null and i.indexprs is null
          and (i.indkey::pg_catalog.int2[])[0:i.indnkeyatts - 1] <@ k.conkey),
  exists (select 1 from pg_catalog.pg_attribute a where a.attrelid = k.conrelid and a.attnum = any (k.conkey) and not a.attnotnull)
from pg_catalog.pg_constraint k
join pg_catalog.pg_class f on f.oid = k.conrelid
join pg_catalog.pg_class t on t.oid = k.confrelid
where k.contype = 'f' and k.conparentid = 0";

/// Those of a schema's tables, to other schemas' too.
const OF_SCHEMA: &str = "
  and (select n.oid from pg_catalog.pg_namespace n where n.nspname = $1) in (f.relnamespace, t.relnamespace)";

/// Those of a table, and those among the tables these join.
const AROUND: &str = "
  and k.conrelid in (select id from near) and k.confrelid in (select id from near)";
const NEAR: &str = "
with near as (
  select pg_catalog.to_regclass($1)::pg_catalog.oid as id
  union select n.confrelid from pg_catalog.pg_constraint n where n.contype = 'f' and n.conparentid = 0 and n.conrelid = pg_catalog.to_regclass($1)
  union select n.conrelid from pg_catalog.pg_constraint n where n.contype = 'f' and n.conparentid = 0 and n.confrelid = pg_catalog.to_regclass($1))";

/// The columns of the tables drawn, by their numbers (`{1,2}`).
const RELATED: &str = "
select c.oid, n.nspname::pg_catalog.text, c.relname::pg_catalog.text, a.attname::pg_catalog.text, pg_catalog.format_type(a.atttypid, a.atttypmod),
  exists (select 1 from pg_catalog.pg_constraint k where k.conrelid = c.oid and k.contype = 'p' and a.attnum = any (k.conkey)),
  exists (select 1 from pg_catalog.pg_constraint k where k.conrelid = c.oid and k.contype = 'f' and a.attnum = any (k.conkey)),
  c.relkind::pg_catalog.text
from pg_catalog.pg_class c
join pg_catalog.pg_namespace n on n.oid = c.relnamespace
join pg_catalog.pg_attribute a on a.attrelid = c.oid and a.attnum > 0 and not a.attisdropped
where c.oid = any ($1::pg_catalog.oid[])
order by c.oid, a.attnum";

/// The primary key's own columns, in its order (not those an index only carries along).
const KEY: &str = "
select a.attname::pg_catalog.text
from pg_catalog.pg_index i
cross join lateral pg_catalog.unnest(i.indkey::pg_catalog.int2[]) with ordinality k(num, pos)
join pg_catalog.pg_attribute a on a.attrelid = i.indrelid and a.attnum = k.num
where i.indrelid = pg_catalog.to_regclass($1) and i.indisprimary and i.indisvalid and k.pos <= i.indnkeyatts
order by k.pos";

/// A table's own foreign keys. `conrelid` has an index and `confrelid` has none: the keys that point to
/// the table are not asked for, there may be thousands.
const POINTS_TO: &str = "
select n.nspname::pg_catalog.text, t.relname::pg_catalog.text, t.relkind::pg_catalog.text,
  array(select a.attname::pg_catalog.text from pg_catalog.unnest(k.conkey) with ordinality x(num, pos)
        join pg_catalog.pg_attribute a on a.attrelid = k.conrelid and a.attnum = x.num order by x.pos),
  array(select a.attname::pg_catalog.text from pg_catalog.unnest(k.confkey) with ordinality x(num, pos)
        join pg_catalog.pg_attribute a on a.attrelid = k.confrelid and a.attnum = x.num order by x.pos)
from pg_catalog.pg_constraint k
join pg_catalog.pg_class t on t.oid = k.confrelid
join pg_catalog.pg_namespace n on n.oid = t.relnamespace
where k.conrelid = pg_catalog.to_regclass($1) and k.contype = 'f' and k.conparentid = 0
order by k.conname, k.oid";

const COLUMN_NAMES: &str = "
select a.attname::pg_catalog.text, pg_catalog.quote_ident(a.attname), pg_catalog.format_type(a.atttypid, a.atttypmod)
from pg_catalog.pg_attribute a
where a.attrelid = pg_catalog.to_regclass($1) and a.attnum > 0 and not a.attisdropped
order by a.attnum";

/// The name a piece of SQL means: without quotes, in lower case.
fn meant(raw: &str) -> String {
    match raw.strip_prefix('"') {
        Some(q) => q.strip_suffix('"').unwrap_or(q).replace("\"\"", "\""),
        None => raw.to_lowercase(),
    }
}

fn kind(relkind: &str) -> Kind {
    match relkind {
        "p" => Kind::Partitioned,
        "v" => Kind::View,
        "m" => Kind::Materialized,
        "f" => Kind::Foreign,
        _ => Kind::Table,
    }
}

impl Postgres {
    pub async fn schemas(&self) -> Result<Vec<Schema>, DbError> {
        let _turn = self.turn.lock().await;
        let rows = self.within(self.ask(SCHEMAS, &[])).await?;
        rows.iter().map(|r| Ok(Schema { name: get(r, 0)?, system: get(r, 1)?, first: get::<Option<bool>>(r, 2)?.unwrap_or(false) })).collect()
    }

    /// A schema's tables and views, by name.
    pub async fn objects(&self, schema: &str) -> Result<Objects, DbError> {
        let sql = format!(
            "select $1, c.relname::pg_catalog.text, c.relkind::pg_catalog.text, c.relispartition, {ESTIMATE}
             from pg_catalog.pg_class c
             where c.relnamespace = (select n.oid from pg_catalog.pg_namespace n where n.nspname = $1) and {KINDS} and not c.relispartition
             order by c.relname limit {}",
            MAX_OBJECTS + 1
        );
        self.listed(&sql, &[schema], MAX_OBJECTS).await
    }

    /// The tables and views whose name holds `text`, in every schema; `sales.ord`: in those whose
    /// name holds `sales`.
    pub async fn find(&self, text: &str) -> Result<Objects, DbError> {
        let text = text.trim().to_lowercase();
        let (schema, name) = text.split_once('.').unwrap_or(("", &text));
        let sql = format!(
            "select n.nspname::pg_catalog.text, c.relname::pg_catalog.text, c.relkind::pg_catalog.text, c.relispartition, {ESTIMATE}
             from pg_catalog.pg_class c join pg_catalog.pg_namespace n on n.oid = c.relnamespace
             where {KINDS} and n.nspname !~ '^pg_(toast|temp_)' and pg_catalog.strpos({LOWER}, $1) > 0
               and pg_catalog.strpos(pg_catalog.lower(n.nspname::pg_catalog.text collate \"default\"), $2) > 0
             order by n.nspname in ('pg_catalog', 'information_schema'), pg_catalog.strpos({LOWER}, $1) > 1, c.relname, n.nspname
             limit {}",
            MAX_FOUND + 1
        );
        self.listed(&sql, &[name, schema], MAX_FOUND).await
    }

    async fn listed(&self, sql: &str, values: &[&str], limit: usize) -> Result<Objects, DbError> {
        let _turn = self.turn.lock().await;
        let rows = self.within(self.ask(sql, values)).await?;
        let items = rows.iter().take(limit).map(|r| Ok(Object { schema: get(r, 0)?, name: get(r, 1)?, kind: kind(&get::<String>(r, 2)?), partition: get(r, 3)?, rows: get(r, 4)? }));
        Ok(Objects { items: items.collect::<Result<_, DbError>>()?, more: rows.len() > limit })
    }

    /// A table's columns, indexes and keys.
    pub async fn structure(&self, schema: &str, name: &str) -> Result<Structure, DbError> {
        let about = format!(
            "select c.relkind::pg_catalog.text, {ESTIMATE}, pg_catalog.obj_description(c.oid, 'pg_class'),
               case when c.relkind = 'p' then pg_catalog.pg_get_partkeydef(c.oid) end,
               case when c.relkind in ('v', 'm') then pg_catalog.pg_get_viewdef(c.oid, true) end
             from pg_catalog.pg_class c where c.oid = pg_catalog.to_regclass($1)"
        );
        let parts = format!(
            "select c.oid::pg_catalog.regclass::pg_catalog.text, coalesce(pg_catalog.pg_get_expr(c.relpartbound, c.oid), '')
             from pg_catalog.pg_inherits i join pg_catalog.pg_class c on c.oid = i.inhrelid
             where i.inhparent = pg_catalog.to_regclass($1) and c.relispartition
             order by c.relname limit {}",
            MAX_FOUND + 1
        );
        let of = full(schema, name);
        let of = [of.as_str()];
        let _turn = self.turn.lock().await;
        let ((about, columns, indexes), (constraints, referenced, parts)) = self
            .within(try_join(
                try_join3(self.ask(&about, &of), self.ask(COLUMNS, &of), self.ask(INDEXES, &of)),
                try_join3(self.ask(CONSTRAINTS, &of), self.ask(REFERENCED, &of), self.ask(&parts, &of)),
            ))
            .await?;
        let Some(about) = about.first() else { return Err(DbError::other(format!("there is no {schema}.{name} any more"))) };
        let named = |rows: &[Row]| rows.iter().map(|r| Ok(Named { name: get(r, 0)?, definition: get(r, 1)? })).collect::<Result<Vec<_>, DbError>>();
        Ok(Structure {
            kind: kind(&get::<String>(about, 0)?),
            rows: get(about, 1)?,
            comment: get(about, 2)?,
            partitioned_by: get(about, 3)?,
            query: get(about, 4)?,
            columns: columns.iter().map(|r| Ok(TableColumn { name: get(r, 0)?, type_name: get(r, 1)?, nullable: get(r, 2)?, default: get(r, 3)?, comment: get(r, 4)?, key: get(r, 5)? })).collect::<Result<_, DbError>>()?,
            indexes: indexes.iter().map(|r| Ok(Index { name: get(r, 0)?, definition: get(r, 1)?, primary: get(r, 2)?, unique: get(r, 3)?, valid: get(r, 4)? })).collect::<Result<_, DbError>>()?,
            constraints: named(&constraints)?,
            referenced_by: named(&referenced)?,
            more_partitions: parts.len() > MAX_FOUND,
            partitions: named(&parts[..parts.len().min(MAX_FOUND)])?,
        })
    }

    /// How a schema's tables point to each other, or those around one of them. Two trips: which
    /// tables there are, then the columns of those drawn.
    pub async fn relations(&self, schema: &str, name: Option<&str>) -> Result<Relations, DbError> {
        const ITSELF: &str = "select pg_catalog.to_regclass($1)::pg_catalog.oid, 0::pg_catalog.int8";
        const ALONE: &str = "
            select null::pg_catalog.oid, pg_catalog.count(*) from pg_catalog.pg_class c
            where c.relnamespace = (select n.oid from pg_catalog.pg_namespace n where n.nspname = $1)
              and c.relkind in ('r', 'p') and not c.relispartition
              and c.oid not in (select k.conrelid from pg_catalog.pg_constraint k where k.contype = 'f' and k.conparentid = 0
                                union all select k.confrelid from pg_catalog.pg_constraint k where k.contype = 'f' and k.conparentid = 0)";
        const ORDER: &str = "\norder by f.relname, k.conname, k.oid";
        let (of, about, links) = match name {
            Some(name) => (full(schema, name), ITSELF, format!("{NEAR}{LINKS}{AROUND}{ORDER}")),
            None => (schema.to_string(), ALONE, format!("{LINKS}{OF_SCHEMA}{ORDER}")),
        };
        let of = [of.as_str()];
        let _turn = self.turn.lock().await;
        let (about, keys) = self.within(try_join(self.ask(about, &of), self.ask(&links, &of))).await?;
        let Some(about) = about.first() else { return Ok(Relations::default()) };
        let centre: Option<u32> = get(about, 0)?;
        if let (Some(name), None) = (name, centre) {
            return Err(DbError::other(format!("there is no {schema}.{name} any more")));
        }
        let ends = keys.iter().map(|r| Ok((get::<u32>(r, 1)?, get::<u32>(r, 2)?))).collect::<Result<Vec<_>, DbError>>()?;
        let (shown, found) = most_related(&ends, centre);
        let place: HashMap<u32, usize> = shown.iter().enumerate().map(|(i, t)| (*t, i)).collect();
        let mut tables: Vec<Related> = shown.iter().map(|_| Related { schema: String::new(), name: String::new(), kind: Kind::Table, columns: vec![] }).collect();
        if !shown.is_empty() {
            let numbers = format!("{{{}}}", shown.iter().map(u32::to_string).collect::<Vec<_>>().join(","));
            for r in self.within(self.ask(RELATED, &[&numbers])).await? {
                let Some(&i) = place.get(&get::<u32>(&r, 0)?) else { continue };
                let t = &mut tables[i];
                (t.schema, t.name, t.kind) = (get(&r, 1)?, get(&r, 2)?, kind(&get::<String>(&r, 7)?));
                t.columns.push(RelatedColumn { name: get(&r, 3)?, type_name: get(&r, 4)?, key: get(&r, 5)?, foreign: get(&r, 6)? });
            }
        }
        let links = keys.iter().zip(ends).filter_map(|(r, (from, to))| {
            let (from, to) = (*place.get(&from)?, *place.get(&to)?);
            // Dropped between the two trips.
            if tables[from].name.is_empty() || tables[to].name.is_empty() {
                return None;
            }
            let link = || -> Result<Link, DbError> { Ok(Link { name: get(r, 0)?, from, to, from_columns: get(r, 3)?, to_columns: get(r, 4)?, unique: get(r, 5)?, optional: get(r, 6)? }) };
            Some(link())
        });
        let links = links.collect::<Result<_, DbError>>()?;
        Ok(Relations { tables, links, found, alone: get::<i64>(about, 1)?.max(0) as usize })
    }

    /// A table's primary key and its own foreign keys, in one trip.
    pub async fn keys(&self, schema: &str, name: &str) -> Result<Keys, DbError> {
        let of = full(schema, name);
        let of = [of.as_str()];
        let _turn = self.turn.lock().await;
        let (key, links) = self.within(try_join(self.ask(KEY, &of), self.ask(POINTS_TO, &of))).await?;
        Ok(Keys {
            key: key.iter().map(|r| get(r, 0)).collect::<Result<_, DbError>>()?,
            links: links
                .iter()
                .map(|r| Ok(KeyLink { schema: get(r, 0)?, name: get(r, 1)?, kind: kind(&get::<String>(r, 2)?), columns: get(r, 3)?, to_columns: get(r, 4)? }))
                .collect::<Result<_, DbError>>()?,
        })
    }

    /// The columns of a table's primary key, in its order.
    async fn key(&self, schema: &str, name: &str) -> Result<Vec<String>, DbError> {
        let _turn = self.turn.lock().await;
        let rows = self.within(self.ask(KEY, &[&full(schema, name)])).await?;
        rows.iter().map(|r| get::<String>(r, 0)).collect()
    }

    /// The statement for all of a table's rows, filtered and ordered as its pages are.
    pub(super) async fn all_rows(&self, ask: &Ask) -> Result<String, DbError> {
        page_sql(ask, Dialect::Postgres, "*", &self.key(&ask.schema, &ask.name).await?, None, None)
    }

    /// A page of a table's rows, reading only, as any statement of the tab: Stop stops it.
    pub async fn page(&self, ask: &Ask, size: usize) -> Result<Page, DbError> {
        let key = self.key(&ask.schema, &ask.name).await?;
        if matches!(&ask.start, Start::After(v) if v.len() != key.len()) {
            return Err(DbError::other("the table's primary key has changed: start from its first page"));
        }
        let (places, values): (Vec<String>, Vec<Option<String>>) = match &ask.start {
            Start::After(v) => v.iter().enumerate().map(|(i, v)| (format!("${}", i + 1), Some(v.clone()))).unzip(),
            _ => Default::default(),
        };
        let sql = page_sql(ask, Dialect::Postgres, "*", &key, (!places.is_empty()).then_some(&places[..]), Some(size))?;
        let rows = self.read(&sql, &values, size).await.map_err(|e| match e {
            DbError::Statement(mut r) => {
                r.place = in_filter(&ask.filter, r.place);
                DbError::Statement(r)
            }
            e => e,
        })?;
        let last = rows.rows.last().filter(|_| rows.more);
        let next = last.map(|last| {
            let values: Option<Vec<String>> = key.iter().map(|k| rows.columns.iter().position(|c| &c.name == k).and_then(|i| last[i].clone())).collect();
            match values {
                Some(v) if !v.is_empty() && ask.shape.sort.is_none() => Start::After(v),
                _ => Start::Skip(rows.rows.len() as u64 + if let Start::Skip(n) = ask.start { n } else { 0 }),
            }
        });
        Ok(Page { rows, key, next })
    }

    /// Tables, views and schemas that begin with `prefix`: in `schema` (as written in the SQL), or
    /// those a name alone finds. None: a statement is running, or a change waits, and typing does not wait for it.
    pub async fn names(&self, schema: Option<&str>, prefix: &str) -> Result<Option<Names>, DbError> {
        let Ok(_turn) = self.turn.try_lock() else { return Ok(None) };
        if self.waits() {
            return Ok(None);
        }
        let sql = format!(
            "select c.relname::pg_catalog.text, pg_catalog.quote_ident(c.relname), case when c.relkind in ('v', 'm') then 'view' else 'table' end, n.nspname::pg_catalog.text
             from pg_catalog.pg_class c join pg_catalog.pg_namespace n on n.oid = c.relnamespace
             where {KINDS} and {LOWER} like $1
               and case when $2 = '' then pg_catalog.pg_table_is_visible(c.oid) else n.nspname = $2 end
             order by n.nspname = 'pg_catalog', c.relispartition, c.relname
             limit {}",
            MAX_FOUND + 1
        );
        const OF_SCHEMAS: &str = "
            select n.nspname::pg_catalog.text, pg_catalog.quote_ident(n.nspname), 'schema', ''
            from pg_catalog.pg_namespace n
            where $2 = '' and n.nspname !~ '^pg_(toast|temp_)' and pg_catalog.lower(n.nspname::pg_catalog.text collate \"default\") like $1
            order by 1";
        let (begins, schema) = (begins(prefix), schema.map(meant).unwrap_or_default());
        let values = [begins.as_str(), schema.as_str()];
        let (tables, schemas) = self.within(try_join(self.ask(&sql, &values), self.ask(OF_SCHEMAS, &values))).await?;
        let items = tables.iter().take(MAX_FOUND).chain(&schemas).map(|r| {
            let kind = match get::<String>(r, 2)?.as_str() {
                "view" => NameKind::View,
                "schema" => NameKind::Schema,
                _ => NameKind::Table,
            };
            Ok(Name { name: get(r, 0)?, sql: get(r, 1)?, kind, detail: get(r, 3)? })
        });
        Ok(Some(Names { items: items.collect::<Result<_, DbError>>()?, more: tables.len() > MAX_FOUND }))
    }

    /// The columns of a table named as in the SQL (`orders`, `sales."Order Lines"`); none when
    /// there is no such table. None: a statement is running.
    pub async fn columns_of(&self, table: &str) -> Result<Option<Names>, DbError> {
        let Ok(_turn) = self.turn.try_lock() else { return Ok(None) };
        if self.waits() {
            return Ok(None);
        }
        match self.within(self.ask(COLUMN_NAMES, &[table])).await {
            Ok(rows) => {
                let items = rows.iter().map(|r| Ok(Name { name: get(r, 0)?, sql: get(r, 1)?, kind: NameKind::Column, detail: get(r, 2)? }));
                Ok(Some(Names { items: items.collect::<Result<_, DbError>>()?, more: false }))
            }
            // Half a name, or one of another database.
            Err(DbError::Statement(_)) => Ok(Some(Names::default())),
            Err(e) => Err(e),
        }
    }

    // ----- Asking -----

    /// A question of Skein's own, its values as text, in one trip.
    async fn ask(&self, sql: &str, values: &[&str]) -> Result<Vec<Row>, DbError> {
        let values: Vec<(&(dyn ToSql + Sync), Type)> = values.iter().map(|v| (v as &(dyn ToSql + Sync), Type::TEXT)).collect();
        match self.client.query_typed(sql, &values).await {
            Ok(r) => Ok(r),
            Err(e) => Err(self.error(e, "", 0).await),
        }
    }

    /// Waits for `asked`, but not for ever: past its time it is cancelled on the server, or the
    /// next statement would wait behind it.
    async fn within<T>(&self, asked: impl Future<Output = Result<T, DbError>>) -> Result<T, DbError> {
        // A transaction left open by a failed read would refuse the question.
        self.tidy().await?;
        match tokio::time::timeout(Duration::from_secs(ASK_SECS), asked).await {
            Ok(r) => r,
            Err(_) => {
                let _ = self.send_cancel().await;
                Err(DbError::other(format!("the database did not say in {ASK_SECS} s: something may hold a lock on it")))
            }
        }
    }
}

fn get<'a, T: tokio_postgres::types::FromSql<'a>>(r: &'a Row, i: usize) -> Result<T, DbError> {
    r.try_get(i).map_err(DbError::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_as_sql_means_them() {
        assert_eq!([meant("Orders"), meant("\"Order \"\"A\"\"\""), meant("\"open")], ["orders", "Order \"A\"", "open"]);
    }
}
