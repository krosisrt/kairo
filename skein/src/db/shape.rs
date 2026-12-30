//! The rows sorted and filtered by a column (OCU-131), as SQL the database runs: over all of the rows, not
//! only those read. What the user typed goes in as a literal, whatever is in it.

use super::browse::quoted;
use super::{first_word, first_word_flat, DbError};
use serde::Deserialize;

/// Whose SQL it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialect {
    Postgres,
    Sqlite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Sort {
    pub column: usize,
    #[serde(default)]
    pub down: bool,
}

/// How a column's `from` and `to` are compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Values {
    #[default]
    Text,
    Number,
    Date,
}

/// What a row must have in one column: all of it holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ColumnFilter {
    pub column: usize,
    pub kind: Values,
    /// The value as text contains this, in capitals or not.
    pub has: Option<String>,
    /// Only these values, or none of these. None is NULL.
    pub only: Option<Vec<Option<String>>>,
    pub not: Vec<Option<String>>,
    pub from: Option<String>,
    /// To this value; a day counts to its end.
    pub to: Option<String>,
}

/// The order and the filters of a table's rows or a query's, by the places of their columns.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shape {
    /// The names of the columns, as they came.
    pub columns: Vec<String>,
    pub sort: Option<Sort>,
    pub filters: Vec<ColumnFilter>,
    /// Not the rows: this column's different values, and how many rows have each, the most first.
    pub count: Option<usize>,
}

impl Dialect {
    fn literal(self, v: &str) -> String {
        let v = v.replace('\'', "''");
        match self {
            // E'…' reads a backslash the same way whatever the server is set to.
            Dialect::Postgres => format!("E'{}'", v.replace('\\', "\\\\")),
            // A NUL would end the statement there.
            Dialect::Sqlite => format!("'{}'", v.replace('\0', "")),
        }
    }

    /// A column's value as text.
    pub(super) fn text(self, c: &str) -> String {
        match self {
            Dialect::Postgres => format!("{c}::pg_catalog.text"),
            Dialect::Sqlite => format!("cast({c} as text)"),
        }
    }
}

fn number(v: &str) -> Result<&str, DbError> {
    let v = v.trim();
    let plain = v.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'));
    if plain && v.parse::<f64>().is_ok() { Ok(v) } else { Err(DbError::other(format!("“{v}” is not a number"))) }
}

impl ColumnFilter {
    fn sql(&self, c: &str, d: Dialect) -> Result<Vec<String>, DbError> {
        let mut out = vec![];
        let text = d.text(c);
        if let Some(has) = self.has.as_deref().filter(|h| !h.is_empty()) {
            let has = d.literal(has);
            out.push(match d {
                Dialect::Postgres => format!("pg_catalog.strpos(pg_catalog.lower({text}), pg_catalog.lower({has})) > 0"),
                Dialect::Sqlite => format!("instr(lower({text}), lower({has})) > 0"),
            });
        }
        let list = |v: &[Option<String>]| v.iter().flatten().map(|v| d.literal(v)).collect::<Vec<_>>().join(", ");
        if let Some(only) = &self.only {
            let (some, null) = (list(only), only.contains(&None));
            out.push(match (some.is_empty(), null) {
                (true, true) => format!("{c} is null"),
                (true, false) => "1 = 0".into(),
                (false, true) => format!("({text} in ({some}) or {c} is null)"),
                (false, false) => format!("{text} in ({some})"),
            });
        }
        if !self.not.is_empty() {
            let (some, null) = (list(&self.not), self.not.contains(&None));
            if null {
                out.push(format!("{c} is not null"));
            }
            if !some.is_empty() {
                // Of a NULL, `not in` says neither yes nor no.
                out.push(if null { format!("{text} not in ({some})") } else { format!("({c} is null or {text} not in ({some}))") });
            }
        }
        let end = |v: &Option<String>| v.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(String::from);
        if let Some(from) = end(&self.from) {
            out.push(format!("{c} >= {}", if self.kind == Values::Number { number(&from)?.to_string() } else { d.literal(&from) }));
        }
        if let Some(to) = end(&self.to) {
            out.push(match (self.kind, d) {
                (Values::Number, _) => format!("{c} <= {}", number(&to)?),
                (Values::Date, Dialect::Postgres) if to.len() == 10 => format!("{c} < {}::pg_catalog.date + 1", d.literal(&to)),
                (Values::Date, Dialect::Sqlite) => format!("substr({c}, 1, {}) <= {}", to.chars().count(), d.literal(&to)),
                _ => format!("{c} <= {}", d.literal(&to)),
            });
        }
        Ok(out)
    }
}

impl Shape {
    fn is_empty(&self) -> bool {
        self.sort.is_none() && self.filters.is_empty() && self.count.is_none()
    }

    /// Every place is one of a column.
    fn check(&self) -> Result<(), DbError> {
        let of = self.sort.iter().map(|s| s.column).chain(self.filters.iter().map(|f| f.column)).chain(self.count);
        if of.into_iter().all(|c| c < self.columns.len()) { Ok(()) } else { Err(DbError::other("there is no such column")) }
    }

    /// What follows `where`, one condition each; `name` gives a column as SQL.
    pub(super) fn conditions(&self, d: Dialect, name: impl Fn(usize) -> String) -> Result<Vec<String>, DbError> {
        self.check()?;
        let mut out = vec![];
        for f in &self.filters {
            out.extend(f.sql(&name(f.column), d)?);
        }
        Ok(out)
    }

    /// What follows `order by`. NULL comes last both ways, as an empty cell does in a CSV file.
    pub(super) fn order(&self, name: impl Fn(usize) -> String) -> Option<String> {
        self.sort.map(|s| format!("{}{} nulls last", name(s.column), if s.down { " desc" } else { "" }))
    }

    /// A query's statement around the query itself. Its columns get names of ours, since two of its own may be
    /// the same, and their own again in the end. `limit`: no more than so many are read (none: all of them).
    pub(super) fn around(&self, sql: &str, d: Dialect, limit: Option<usize>) -> Result<String, DbError> {
        if self.is_empty() {
            return Ok(sql.into());
        }
        let word = if d == Dialect::Sqlite { first_word_flat(sql) } else { first_word(sql) };
        if !matches!(word.as_str(), "select" | "with" | "values" | "table") {
            return Err(DbError::other("only the rows of a SELECT can be sorted and filtered"));
        }
        let name = |i: usize| format!("c{}", i + 1);
        let conditions = self.conditions(d, name)?;
        let all: Vec<String> = (0..self.columns.len()).map(name).collect();
        let shown = match self.count {
            Some(c) => format!("{}, count(*)", d.text(&name(c))),
            None => self.columns.iter().zip(&all).map(|(own, c)| if own.is_empty() { c.clone() } else { format!("{c} as {}", quoted(own)) }).collect::<Vec<_>>().join(", "),
        };
        let mut out = format!("with kairo_rows ({}) as (\n{sql}\n)\nselect {shown} from kairo_rows", all.join(", "));
        if !conditions.is_empty() {
            out += &format!("\nwhere {}", conditions.join("\n  and "));
        }
        if self.count.is_some() {
            out += COUNTED;
        } else if let Some(order) = self.order(name) {
            out += &format!("\norder by {order}");
        }
        // Told how many are wanted, a database need not sort the rest: of a million different values PostgreSQL counts
        // the most frequent in a seventh of the time, and SQLite sorts a million rows in a fourth. Not PostgreSQL's
        // sorting: for the 10,000 rows of a result it takes as long or longer.
        if let Some(limit) = limit.filter(|_| self.count.is_some() || d == Dialect::Sqlite) {
            // One more, to know whether there was more.
            out += &format!("\nlimit {}", limit + 1);
        }
        Ok(out)
    }
}

/// The end of a statement that counts a column's values.
pub(super) const COUNTED: &str = "\ngroup by 1\norder by 2 desc, 1";

#[cfg(test)]
mod tests {
    use super::*;

    fn some(v: &[&str]) -> Vec<Option<String>> {
        v.iter().map(|v| Some(v.to_string())).collect()
    }

    #[test]
    fn what_was_typed_stays_a_value() {
        let f = ColumnFilter { has: Some(r"a\' or 1=1 --".into()), ..Default::default() };
        assert_eq!(f.sql("c", Dialect::Postgres).unwrap(), [r"pg_catalog.strpos(pg_catalog.lower(c::pg_catalog.text), pg_catalog.lower(E'a\\'' or 1=1 --')) > 0"]);
        assert_eq!(f.sql("c", Dialect::Sqlite).unwrap(), [r"instr(lower(cast(c as text)), lower('a\'' or 1=1 --')) > 0"]);
        for bad in ["1 or 1=1", "abc", "inf", "1;", ""] {
            assert!(number(bad).is_err(), "{bad}");
        }
        assert_eq!((number(" -1.5e3 ").unwrap(), number(".5").unwrap()), ("-1.5e3", ".5"));
    }

    #[test]
    fn values_and_null() {
        let sql = |only: Option<Vec<Option<String>>>, not: Vec<Option<String>>| ColumnFilter { only, not, ..Default::default() }.sql("c", Dialect::Sqlite).unwrap().join(" and ");
        let with_null = || some(&["a", "b"]).into_iter().chain([None]).collect::<Vec<_>>();
        assert_eq!(sql(Some(some(&["a", "b"])), vec![]), "cast(c as text) in ('a', 'b')");
        assert_eq!(sql(Some(with_null()), vec![]), "(cast(c as text) in ('a', 'b') or c is null)");
        assert_eq!(sql(Some(vec![None]), vec![]), "c is null");
        assert_eq!(sql(Some(vec![]), vec![]), "1 = 0");
        assert_eq!(sql(None, some(&["a"])), "(c is null or cast(c as text) not in ('a'))");
        assert_eq!(sql(None, with_null()), "c is not null and cast(c as text) not in ('a', 'b')");
    }

    #[test]
    fn a_query_is_wrapped_with_its_names() {
        let mut s = Shape { columns: vec!["id".into(), "id".into(), "a\"b".into()], ..Default::default() };
        assert_eq!(s.around("select 1 -- x", Dialect::Postgres, Some(5)).unwrap(), "select 1 -- x");
        s.sort = Some(Sort { column: 1, down: true });
        s.filters = vec![ColumnFilter { column: 0, kind: Values::Number, from: Some("2".into()), to: Some(" ".into()), ..Default::default() }];
        let whole = "with kairo_rows (c1, c2, c3) as (\nselect 1 -- x\n)\nselect c1 as \"id\", c2 as \"id\", c3 as \"a\"\"b\" from kairo_rows\nwhere c1 >= 2\norder by c2 desc nulls last";
        assert_eq!(s.around("select 1 -- x", Dialect::Postgres, None).unwrap(), whole);
        assert_eq!(s.around("select 1 -- x", Dialect::Postgres, Some(5)).unwrap(), whole);
        assert_eq!(s.around("select 1 -- x", Dialect::Sqlite, Some(5)).unwrap(), format!("{whole}\nlimit 6"));
        s.count = Some(2);
        assert!(s.around("select 1", Dialect::Postgres, Some(200)).unwrap().ends_with("\norder by 2 desc, 1\nlimit 201"));
        assert!(s.around("select 1", Dialect::Sqlite, Some(200)).unwrap().ends_with("select cast(c3 as text), count(*) from kairo_rows\nwhere c1 >= 2\ngroup by 1\norder by 2 desc, 1\nlimit 201"));
        for no in ["show all", "explain select 1", "update t set a = 1 returning a", "pragma table_info(t)"] {
            assert!(s.around(no, Dialect::Sqlite, None).is_err(), "{no}");
        }
        s.count = Some(3);
        assert!(s.around("select 1", Dialect::Sqlite, None).is_err());
    }
}
