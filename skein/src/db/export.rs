//! A result or a table written to a file (SKEIN-68, docs/postgres/PROPOSAL.md §3, P6): all of its
//! rows, one after the other, as CSV or JSON, the same for every database.
//!
//! The rows go to a file beside the one asked for, which takes its name only when all is written:
//! an export that fails or is stopped leaves what was there as it was.

use super::browse::{in_filter, Ask};
use super::shape::Shape;
use super::{Column, DbError};
use serde::Deserialize;
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Csv,
    Json,
}

/// What is exported.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum What {
    /// A query and the values it takes.
    Query {
        sql: String,
        values: Vec<Option<String>>,
        /// Sorted and filtered as they are shown.
        #[serde(default)]
        shape: Shape,
    },
    /// A table's rows, filtered and ordered as they are shown; from its first, wherever `start` is.
    Table(Ask),
}

impl What {
    /// An error's place, for a table, in its filter: the rest of the statement is Skein's.
    pub(super) fn error(&self, e: DbError) -> DbError {
        match (self, e) {
            (What::Table(ask), DbError::Statement(mut r)) => {
                r.place = in_filter(&ask.filter, r.place);
                DbError::Statement(r)
            }
            (_, e) => e,
        }
    }
}

/// A value on its way out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cell<'a> {
    Null,
    Text(&'a str),
    /// A number, or JSON: written as it is where JSON allows it.
    Bare(&'a str),
    Bool(bool, &'a str),
}

/// Bytes gathered before they are written.
const CHUNK: usize = 1024 * 1024;

/// The file being written. Dropped before [`finish`](Self::finish), it is removed.
pub(super) struct Out {
    format: Format,
    to: PathBuf,
    part: PathBuf,
    file: Option<std::fs::File>,
    text: Vec<u8>,
    /// The columns' names as JSON writes them.
    keys: Vec<String>,
    rows: u64,
    count: Arc<AtomicU64>,
}

impl Out {
    pub fn new(format: Format, to: &Path, count: Arc<AtomicU64>) -> Result<Out, DbError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // Through a link to the file it leads to: a rename would put a file in the link's place.
        let to = std::fs::canonicalize(to).unwrap_or_else(|_| to.to_path_buf());
        let name = to.file_name().ok_or_else(|| DbError::other("the file has no name"))?.to_string_lossy().into_owned();
        // A name has 255 bytes at most.
        let short: String = name.chars().take(40).collect();
        let part = to.with_file_name(format!(".{short}.{}-{}.part", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&part).map_err(|e| failed(&to, e))?;
        Ok(Out { format, to, part, file: Some(file), text: Vec::new(), keys: vec![], rows: 0, count })
    }

    pub fn columns(&mut self, columns: &[Column]) {
        match self.format {
            Format::Csv => {
                let names: Vec<Cell<'_>> = columns.iter().map(|c| Cell::Text(&c.name)).collect();
                self.line(&names);
            }
            Format::Json => {
                self.keys = distinct(columns.iter().map(|c| c.name.as_str())).iter().map(|n| quoted(n)).collect();
                self.text.push(b'[');
            }
        }
    }

    pub fn row(&mut self, cells: &[Cell<'_>]) {
        match self.format {
            Format::Csv => self.line(cells),
            Format::Json => {
                self.text.extend_from_slice(if self.rows == 0 { b"\n{" } else { b",\n{" });
                for (i, (key, cell)) in self.keys.iter().zip(cells).enumerate() {
                    if i > 0 {
                        self.text.push(b',');
                    }
                    self.text.extend_from_slice(key.as_bytes());
                    self.text.push(b':');
                    match cell {
                        Cell::Null => self.text.extend_from_slice(b"null"),
                        Cell::Bool(b, _) => self.text.extend_from_slice(if *b { b"true" } else { b"false" }),
                        // `NaN` is a number to a database and nothing to JSON.
                        Cell::Bare(t) if serde_json::from_str::<serde::de::IgnoredAny>(t).is_ok() => self.text.extend_from_slice(t.as_bytes()),
                        Cell::Bare(t) | Cell::Text(t) => self.text.extend_from_slice(quoted(t).as_bytes()),
                    }
                }
                self.text.push(b'}');
            }
        }
        self.rows += 1;
    }

    /// A line of CSV as PostgreSQL's COPY writes it: NULL is nothing, an empty text `""`.
    fn line(&mut self, cells: &[Cell<'_>]) {
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                self.text.push(b',');
            }
            let (Cell::Text(t) | Cell::Bare(t) | Cell::Bool(_, t)) = cell else { continue };
            if t.is_empty() || *t == "\\." || t.starts_with(' ') || t.ends_with(' ') || t.contains([',', '"', '\n', '\r']) {
                self.text.push(b'"');
                self.text.extend_from_slice(t.replace('"', "\"\"").as_bytes());
                self.text.push(b'"');
            } else {
                self.text.extend_from_slice(t.as_bytes());
            }
        }
        // One empty value alone would be an empty line, which many programs skip.
        if matches!(cells, [Cell::Null]) {
            self.text.extend_from_slice(b"\"\"");
        }
        self.text.push(b'\n');
    }

    pub fn full(&self) -> bool {
        self.text.len() >= CHUNK
    }

    /// Writes what is gathered. It may wait for the disk: not for an async worker.
    pub fn flush(&mut self) -> Result<(), DbError> {
        if let Some(f) = &mut self.file {
            f.write_all(&self.text).map_err(|e| failed(&self.to, e))?;
        }
        self.text.clear();
        self.count.store(self.rows, Ordering::Relaxed);
        Ok(())
    }

    /// Writes the rest and gives the file its name. Returns how many rows it holds.
    pub fn finish(mut self) -> Result<u64, DbError> {
        if self.format == Format::Json {
            self.text.extend_from_slice(if self.rows == 0 { b"]\n" } else { b"\n]\n" });
        }
        self.flush()?;
        if let Some(f) = self.file.as_ref() {
            f.sync_all().map_err(|e| failed(&self.to, e))?;
        }
        std::fs::rename(&self.part, &self.to).map_err(|e| failed(&self.to, e))?;
        self.file = None;
        Ok(self.rows)
    }
}

impl Drop for Out {
    fn drop(&mut self) {
        if self.file.take().is_some() {
            let _ = std::fs::remove_file(&self.part);
        }
    }
}

fn failed(to: &Path, e: std::io::Error) -> DbError {
    DbError::other(format!("{}: {e}", to.display()))
}

fn quoted(t: &str) -> String {
    serde_json::to_string(t).unwrap_or_default()
}

/// Columns may share a name, and an object's keys may not: the second `id` is `id_2`.
fn distinct<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let names: Vec<&str> = names.collect();
    let mut taken: HashSet<String> = HashSet::new();
    names
        .iter()
        .map(|n| {
            let mut name = n.to_string();
            let mut i = 2;
            while taken.contains(&name) || (i > 2 && names.contains(&name.as_str())) {
                name = format!("{n}_{i}");
                i += 1;
            }
            taken.insert(name.clone());
            name
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(format: Format, names: &[&str], rows: &[&[Cell<'_>]]) -> String {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("out");
        let mut out = Out::new(format, &to, Arc::default()).unwrap();
        out.columns(&names.iter().map(|n| Column { name: n.to_string(), type_name: String::new(), numeric: false }).collect::<Vec<_>>());
        rows.iter().for_each(|r| out.row(r));
        assert_eq!(out.finish().unwrap(), rows.len() as u64);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        std::fs::read_to_string(to).unwrap()
    }

    use Cell::{Bare, Bool, Null, Text};

    #[test]
    fn csv_as_copy_writes_it() {
        let rows: &[&[Cell<'_>]] = &[&[Bare("1"), Text("a,\"b\"\nc")], &[Null, Text("")], &[Bool(true, "t"), Text("é")]];
        assert_eq!(written(Format::Csv, &["id", "the, note"], rows), "id,\"the, note\"\n1,\"a,\"\"b\"\"\nc\"\n,\"\"\nt,é\n");
    }

    #[test]
    fn json_keeps_what_json_has() {
        let rows: &[&[Cell<'_>]] = &[&[Bare("12345678901234567890.50"), Text("a\"\n"), Bare("{\"a\": [1]}")], &[Bare("NaN"), Null, Bool(false, "f")]];
        let text = written(Format::Json, &["n", "id", "id"], rows);
        assert_eq!(text, "[\n{\"n\":12345678901234567890.50,\"id\":\"a\\\"\\n\",\"id_2\":{\"a\": [1]}},\n{\"n\":\"NaN\",\"id\":null,\"id_2\":false}\n]\n");
        assert_eq!(written(Format::Json, &["n"], &[]), "[]\n");
        assert_eq!(distinct(["a", "a", "a_2", "a"].into_iter()), ["a", "a_3", "a_2", "a_4"]);
    }

    #[test]
    fn what_is_not_finished_leaves_the_file_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("out.csv");
        std::fs::write(&to, "before").unwrap();
        let mut out = Out::new(Format::Csv, &to, Arc::default()).unwrap();
        out.row(&[Text("x")]);
        out.flush().unwrap();
        drop(out);
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "before");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
