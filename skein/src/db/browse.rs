//! What a database holds, for the query tab's list, a table's rows and structure, and the names
//! the editor completes (SKEIN-68, docs/postgres/PROPOSAL.md §3, P4). Every kind of database
//! answers in these terms.
//!
//! Nothing here reads a whole database at once: a schema's tables come when it is opened, a
//! table's columns when they are asked for, and each answer has a limit it says it reached.

use super::Rows;
use serde::{Deserialize, Serialize};

/// Objects listed for one schema. Past it the list says so, and its search finds the rest.
pub const MAX_OBJECTS: usize = 20_000;
/// Answers to a search, and names offered at a time.
pub const MAX_FOUND: usize = 200;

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
pub(super) fn page_sql(ask: &Ask, columns: &str, key: &[String], after: Option<&[String]>, size: Option<usize>) -> String {
    let mut sql = format!("select {columns} from {}", full(&ask.schema, &ask.name));
    let mut joint = "\nwhere";
    if !ask.filter.trim().is_empty() {
        sql += &format!("{joint} (\n{}\n)", ask.filter);
        joint = "\n  and";
    }
    let names: Vec<String> = key.iter().map(|k| quoted(k)).collect();
    if let Some(after) = after {
        sql += &format!("{joint} ({}) {} ({})", names.join(", "), if ask.last_first { '<' } else { '>' }, after.join(", "));
    }
    if !names.is_empty() {
        let turn = if ask.last_first { " desc" } else { "" };
        sql += &format!("\norder by {}{turn}", names.join(&format!("{turn}, ")));
    }
    let Some(size) = size else { return sql };
    sql += &format!("\nlimit {}", size + 1);
    if let Start::Skip(n) = ask.start {
        sql += &format!(" offset {n}");
    }
    sql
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

    fn ask(filter: &str, start: Start, last_first: bool) -> Ask {
        Ask { schema: "sales".into(), name: "Order \"A\"".into(), filter: filter.into(), start, last_first }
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
    fn an_error_in_the_filter_keeps_its_place() {
        assert_eq!(in_filter("a = 1\n and b", Some((4, 6))), Some((2, 6)));
        assert_eq!(in_filter("a = 1", Some((4, 1))), None);
        assert_eq!(in_filter("a = 1", Some((1, 15))), None);
        assert_eq!(in_filter("", Some((3, 1))), None);
    }

    #[test]
    fn what_begins_with_a_name() {
        assert_eq!(begins("Or_d%"), "or\\_d\\%%");
        assert_eq!(full("a\"b", "c"), "\"a\"\"b\".\"c\"");
    }
}
