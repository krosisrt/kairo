//! What a database holds, for the query tab's list, a table's rows and structure, and the names
//! the editor completes (SKEIN-68, docs/postgres/PROPOSAL.md §3, P4). Every kind of database
//! answers in these terms.
//!
//! Nothing here reads a whole database at once: a schema's tables come when it is opened, a
//! table's columns when they are asked for, and each answer has a limit it says it reached.

use super::shape::{Dialect, Shape, COUNTED};
use super::{DbError, Rows};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

/// Objects listed for one schema. Past it the list says so, and its search finds the rest.
pub const MAX_OBJECTS: usize = 20_000;
/// Answers to a search, and names offered at a time.
pub const MAX_FOUND: usize = 200;
/// Tables in one drawing of relations: past it nobody can read it, and drawing it takes long.
pub const MAX_RELATED: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schema {
    pub name: String,
    /// The database's own (`pg_catalog`): listed last.
    pub system: bool,
    /// Where a name without a schema is made: open from the start.
    pub first: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Table,
    /// A table whose rows are in its partitions.
    Partitioned,
    View,
    /// A view whose rows are kept.
    Materialized,
    /// A table of another server.
    Foreign,
    /// A table a module of the database makes up (SQLite's full-text search).
    Virtual,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Object {
    pub schema: String,
    pub name: String,
    pub kind: Kind,
    /// One of a partitioned table's parts: left out of its schema's list, found by a search and in
    /// its table's structure.
    pub partition: bool,
    /// The database's estimate, when it has one. Never a count.
    pub rows: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Objects {
    pub items: Vec<Object>,
    pub more: bool,
}

// ----- A table's structure -----

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableColumn {
    pub name: String,
    /// With its size: `character varying(40)`.
    pub type_name: String,
    pub nullable: bool,
    /// In the primary key.
    pub key: bool,
    /// The value a new row gets, or how it is made (`identity`, `generated: …`).
    pub default: Option<String>,
    pub comment: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub name: String,
    pub definition: String,
    pub primary: bool,
    pub unique: bool,
    /// False: its build failed or goes on, and queries do not use it.
    pub valid: bool,
}

/// A constraint, a partition or a table that refers to this one: a name and what it says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Named {
    pub name: String,
    pub definition: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Structure {
    pub kind: Kind,
    pub rows: Option<i64>,
    pub comment: Option<String>,
    pub columns: Vec<TableColumn>,
    pub indexes: Vec<Index>,
    pub constraints: Vec<Named>,
    /// Foreign keys of other tables that point here.
    pub referenced_by: Vec<Named>,
    /// How it is partitioned, and its first [`MAX_FOUND`] partitions.
    pub partitioned_by: Option<String>,
    pub partitions: Vec<Named>,
    pub more_partitions: bool,
    /// A view's query.
    pub query: Option<String>,
}

// ----- Relations (OCU-94) -----

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedColumn {
    pub name: String,
    pub type_name: String,
    /// In the primary key.
    pub key: bool,
    /// In a foreign key, drawn here or not.
    pub foreign: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Related {
    pub schema: String,
    pub name: String,
    pub kind: Kind,
    pub columns: Vec<RelatedColumn>,
}

/// A foreign key: `from` holds the columns, `to` is what they point to, both as places in
/// [`Relations::tables`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    /// Empty: the database gives it none.
    pub name: String,
    pub from: usize,
    pub to: usize,
    pub from_columns: Vec<String>,
    pub to_columns: Vec<String>,
    /// At most one row of `from` for each of `to`.
    pub unique: bool,
    /// A row of `from` may point to nothing.
    pub optional: bool,
}

/// How tables point to each other: those around one table, or a schema's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Relations {
    /// The table asked about first, then those with the most relations. Empty: there are none.
    pub tables: Vec<Related>,
    pub links: Vec<Link>,
    /// How many tables have a relation: more than `tables` past [`MAX_RELATED`].
    pub found: usize,
    /// The schema's tables with none, which are not in the drawing.
    pub alone: usize,
}

/// What a table's rows say beyond their columns: its primary key, and where its foreign keys lead.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Keys {
    pub key: Vec<String>,
    pub links: Vec<KeyLink>,
}

/// A foreign key of the table asked about: its columns, and the table and columns they point to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyLink {
    pub columns: Vec<String>,
    pub schema: String,
    pub name: String,
    pub kind: Kind,
    pub to_columns: Vec<String>,
}

/// The names in the foreign keys of an answer, in bytes. A key may leave out the other table's columns, and
/// a small SQLite file can have thousands of such keys to a table whose column has a name of a megabyte.
pub(super) const MAX_KEY_TEXT: usize = 8 << 20;

/// The tables to draw of those `links` join, and how many they are in all: `centre` first, then
/// those with the most relations.
pub(super) fn most_related<T: Copy + Eq + Hash>(links: &[(T, T)], centre: Option<T>) -> (Vec<T>, usize) {
    let mut count: HashMap<T, usize> = HashMap::new();
    let mut found = Vec::new();
    for t in links.iter().flat_map(|&(a, b)| [a, b]) {
        let n = count.entry(t).or_default();
        if *n == 0 {
            found.push(t);
        }
        *n += 1;
    }
    let all = found.len();
    // A stable sort: those with as many stay in the order they came in.
    found.sort_by_key(|t| (Some(*t) != centre, std::cmp::Reverse(count[t])));
    found.truncate(MAX_RELATED);
    (found, all)
}

/// The links of `centre`, and those among the tables these join.
pub(super) fn around<T: Copy + Eq + Hash>(links: &[(T, T)], centre: T) -> HashSet<T> {
    let mut near: HashSet<T> = links.iter().filter(|(a, b)| *a == centre || *b == centre).flat_map(|&(a, b)| [a, b]).collect();
    near.insert(centre);
    near
}

// ----- A table's rows -----

/// Where a page begins.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Start {
    #[default]
    First,
    /// After the row whose key has these values: as quick at the end of a large table as at its
    /// start, and no row is shown twice or missed when others come and go.
    After(Vec<String>),
    /// Past so many rows, for what has no primary key.
    Skip(u64),
}

/// The rows asked for of a table or view.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub schema: String,
    pub name: String,
    /// A condition in SQL, as after `where`; empty: every row.
    #[serde(default)]
    pub filter: String,
    #[serde(default)]
    pub start: Start,
    /// The highest keys first.
    #[serde(default)]
    pub last_first: bool,
    /// Ordered by a column, its key then deciding between equals, and filtered by columns.
    #[serde(default)]
    pub shape: Shape,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub rows: Rows,
    /// The columns in whose order the rows are, the primary key's as a rule; none: in no order.
    pub key: Vec<String>,
    /// Where the next page begins, when there is one.
    pub next: Option<Start>,
}

// ----- Names to complete -----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NameKind {
    Table,
    View,
    Schema,
    Column,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Name {
    pub name: String,
    /// As it must stand in SQL: in quotes when it needs them.
    pub sql: String,
    pub kind: NameKind,
    /// A column's type, a table's schema.
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Names {
    pub items: Vec<Name>,
    /// Others begin the same way.
    pub more: bool,
}

// ----- The SQL the databases share -----

/// A name as SQL, whatever is in it.
pub(super) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub(super) fn full(schema: &str, name: &str) -> String {
    format!("{}.{}", quoted(schema), quoted(name))
}

/// A LIKE pattern for what begins with `prefix`.
pub(super) fn begins(prefix: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + 1);
    for c in prefix.to_lowercase().chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

/// The statement for a page of `size` rows and one more (none: every row), showing `columns`. `after`: the values of
/// the key it begins after, as SQL. The filter is on lines of its own, so a comment at its end ends
/// with it.
pub(super) fn page_sql(ask: &Ask, d: Dialect, columns: &str, key: &[String], after: Option<&[String]>, size: Option<usize>) -> Result<String, DbError> {
    let name = |i: usize| quoted(&ask.shape.columns[i]);
    let conditions = ask.shape.conditions(d, name)?;
    let columns = ask.shape.count.map_or(columns.to_string(), |c| format!("{}, count(*)", d.text(&name(c))));
    let mut sql = format!("select {columns} from {}", full(&ask.schema, &ask.name));
    let mut joint = "\nwhere";
    if !ask.filter.trim().is_empty() {
        sql += &format!("{joint} (\n{}\n)", ask.filter);
        joint = "\n  and";
    }
    for c in conditions {
        sql += &format!("{joint} {c}");
        joint = "\n  and";
    }
    let names: Vec<String> = key.iter().map(|k| quoted(k)).collect();
    if let Some(after) = after {
        sql += &format!("{joint} ({}) {} ({})", names.join(", "), if ask.last_first { '<' } else { '>' }, after.join(", "));
    }
    if ask.shape.count.is_some() {
        sql += COUNTED;
    } else if let Some(order) = ask.shape.order(name) {
        sql += &format!("\norder by {}", [vec![order], names].concat().join(", "));
    } else if !names.is_empty() {
        let turn = if ask.last_first { " desc" } else { "" };
        sql += &format!("\norder by {}{turn}", names.join(&format!("{turn}, ")));
    }
    let Some(size) = size else { return Ok(sql) };
    sql += &format!("\nlimit {}", size + 1);
    if let Start::Skip(n) = ask.start {
        sql += &format!(" offset {n}");
    }
    Ok(sql)
}

/// A place in the page's statement as one in its filter, which begins on its third line.
pub(super) fn in_filter(filter: &str, place: Option<(usize, usize)>) -> Option<(usize, usize)> {
    let (line, column) = place?;
    let lines = filter.split('\n').count();
    (!filter.trim().is_empty() && line > 2 && line <= 2 + lines).then(|| (line - 2, column))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::shape::{ColumnFilter, Sort};

    fn page_sql(ask: &Ask, columns: &str, key: &[String], after: Option<&[String]>, size: Option<usize>) -> String {
        super::page_sql(ask, Dialect::Sqlite, columns, key, after, size).unwrap()
    }

    fn ask(filter: &str, start: Start, last_first: bool) -> Ask {
        Ask { schema: "sales".into(), name: "Order \"A\"".into(), filter: filter.into(), start, last_first, shape: Shape::default() }
    }

    #[test]
    fn the_statement_of_a_page() {
        let key = ["region".to_string(), "id".into()];
        assert_eq!(page_sql(&ask(" ", Start::First, false), "*", &[], None, Some(500)), "select * from \"sales\".\"Order \"\"A\"\"\"\nlimit 501");
        assert_eq!(page_sql(&ask("", Start::Skip(500), true), "*", &[], None, Some(500)), "select * from \"sales\".\"Order \"\"A\"\"\"\nlimit 501 offset 500");
        assert_eq!(page_sql(&ask("", Start::First, false), "*", &["id".into()], None, None), "select * from \"sales\".\"Order \"\"A\"\"\"\norder by \"id\"");
        let after = ["$1".to_string(), "$2".into()];
        assert_eq!(
            page_sql(&ask("a = 1 -- why", Start::First, true), "*", &key, Some(&after), Some(10)),
            "select * from \"sales\".\"Order \"\"A\"\"\"\nwhere (\na = 1 -- why\n)\n  and (\"region\", \"id\") < ($1, $2)\norder by \"region\" desc, \"id\" desc\nlimit 11"
        );
        assert!(page_sql(&ask("", Start::First, false), "\"id\", *", &key[1..], Some(&after[..1]), Some(10)).contains("\nwhere (\"id\") > ($1)\norder by \"id\"\n"));
    }

    #[test]
    fn the_statement_of_a_page_by_a_column() {
        let mut a = ask("a = 1 -- why", Start::Skip(10), true);
        a.shape = Shape {
            columns: vec!["id".into(), "to\"tal".into()],
            sort: Some(Sort { column: 1, down: true }),
            filters: vec![ColumnFilter { column: 0, only: Some(vec![Some("7".into())]), ..Default::default() }],
            count: None,
        };
        let from = "from \"sales\".\"Order \"\"A\"\"\"\nwhere (\na = 1 -- why\n)\n  and cast(\"id\" as text) in ('7')\n";
        assert_eq!(page_sql(&a, "*", &["id".into()], None, Some(10)), format!("select * {from}order by \"to\"\"tal\" desc nulls last, \"id\"\nlimit 11 offset 10"));
        a.shape.count = Some(1);
        a.start = Start::First;
        assert_eq!(page_sql(&a, "*", &["id".into()], None, Some(200)), format!("select cast(\"to\"\"tal\" as text), count(*) {from}group by 1\norder by 2 desc, 1\nlimit 201"));
        a.shape.count = Some(2);
        assert!(super::page_sql(&a, Dialect::Postgres, "*", &[], None, None).is_err());
    }

    #[test]
    fn an_error_in_the_filter_keeps_its_place() {
        assert_eq!(in_filter("a = 1\n and b", Some((4, 6))), Some((2, 6)));
        assert_eq!(in_filter("a = 1", Some((4, 1))), None);
        assert_eq!(in_filter("a = 1", Some((1, 15))), None);
        assert_eq!(in_filter("", Some((3, 1))), None);
    }

    #[test]
    fn the_tables_with_the_most_relations() {
        // 0 is joined to 1 to 99, and 99 to itself and 98.
        let mut links: Vec<(usize, usize)> = (1..100).map(|n| (n, 0)).collect();
        links.extend([(99, 99), (99, 98)]);
        let (tables, all) = most_related(&links, None);
        assert_eq!((tables.len(), all, &tables[..4]), (MAX_RELATED, 100, &[0, 99, 98, 1][..]));
        assert_eq!(most_related(&links, Some(50)).0[..3], [50, 0, 99]);
        assert_eq!(most_related::<usize>(&[], None), (vec![], 0));
        assert_eq!(around(&links, 98), HashSet::from([98, 0, 99]));
    }

    #[test]
    fn what_begins_with_a_name() {
        assert_eq!(begins("Or_d%"), "or\\_d\\%%");
        assert_eq!(full("a\"b", "c"), "\"a\"\"b\".\"c\"");
    }
}
