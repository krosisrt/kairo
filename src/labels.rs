//! Labels for notes and files (docs/labels/PLAN.md): a name, a colour and a tint, given to files by hand.
//!
//! Kept in a database of its own, `labels.db`: the index can be deleted and built again, and nothing is ever
//! written to a labelled file. A label has an id, so its name can change without touching any file's labels.
//!
//! A file is known by its path. One renamed or moved outside Kairo is found again by what stays the same then:
//! its device, inode, size and birth ([`Labels::settle_paths`], [`Labels::settle_all`]). Only a single match counts;
//! otherwise the labels wait under the old path, where the file may come back.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::indexer::UNDER_PATH;

const SCHEMA_VERSION: i64 = 1;
/// Daily copies kept.
const KEEP_COPIES: usize = 7;
pub const MAX_NAME: usize = 60;
pub const TINTS: [&str; 4] = ["off", "light", "medium", "strong"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Label {
    pub id: i64,
    pub name: String,
    /// `#rrggbb`.
    pub colour: String,
    /// One of [`TINTS`].
    pub tint: String,
}

/// A file and its labels, the highest first. None left: the file has no labels any more, or is not there now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileLabels {
    pub path: String,
    pub labels: Vec<i64>,
}

/// What stays the same when a file is renamed or moved on its disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Mark {
    device: i64,
    inode: i64,
    size: i64,
    /// When the file was made, in ns; 0 where the disk does not say. An inode is given out again after a deletion.
    born: i64,
}

impl Mark {
    /// Of a regular file; none for a folder, a link or what is not there.
    fn of(path: &Path) -> Option<Mark> {
        let m = std::fs::symlink_metadata(path).ok()?;
        if !m.is_file() {
            return None;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // The same bits, signed: SQLite has no unsigned integers.
            let born = m.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i64);
            Some(Mark { device: m.dev() as i64, inode: m.ino() as i64, size: m.len() as i64, born })
        }
        #[cfg(not(unix))]
        None
    }
}

/// Whether nothing is at `path`. A folder that can't be read leaves it open: then it is not called gone.
fn gone(path: &str) -> bool {
    matches!(std::fs::symlink_metadata(path), Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory))
}

pub struct Labels {
    db: Connection,
    /// Where the daily copies go; none for a store without a file (tests).
    copies: Option<PathBuf>,
    /// The day of the last copy made or found.
    copied: Option<String>,
}

impl Labels {
    pub fn open(path: &Path, copies: &Path) -> Result<Labels> {
        Self::with(Connection::open(path)?, Some(copies.to_path_buf()))
    }

    pub fn in_memory() -> Result<Labels> {
        Self::with(Connection::open_in_memory()?, None)
    }

    fn with(db: Connection, copies: Option<PathBuf>) -> Result<Labels> {
        db.execute_batch("PRAGMA busy_timeout=10000; PRAGMA foreign_keys=ON;")?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            bail!("the labels were written by a newer Kairo");
        }
        if version < 1 {
            db.execute_batch(
                "BEGIN;
                 CREATE TABLE label (
                     id         INTEGER PRIMARY KEY AUTOINCREMENT,
                     name       TEXT NOT NULL,
                     name_key   TEXT NOT NULL UNIQUE,
                     colour     TEXT NOT NULL,
                     tint       TEXT NOT NULL,
                     sort_order INTEGER NOT NULL
                 );
                 CREATE TABLE file (
                     id      INTEGER PRIMARY KEY,
                     path    TEXT NOT NULL UNIQUE,
                     device  INTEGER,
                     inode   INTEGER,
                     size    INTEGER,
                     born    INTEGER,
                     seen_at INTEGER NOT NULL
                 );
                 CREATE TABLE file_label (
                     file_id  INTEGER NOT NULL REFERENCES file(id) ON DELETE CASCADE,
                     label_id INTEGER NOT NULL REFERENCES label(id) ON DELETE CASCADE,
                     PRIMARY KEY (file_id, label_id)
                 ) WITHOUT ROWID;
                 CREATE INDEX file_label_label ON file_label(label_id);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        Ok(Labels { db, copies, copied: None })
    }

    // ----- Labels -----

    /// Every label, the highest first.
    pub fn labels(&self) -> Result<Vec<Label>> {
        let mut st = self.db.prepare_cached("SELECT id, name, colour, tint FROM label ORDER BY sort_order, id")?;
        let rows = st.query_map([], |r| Ok(Label { id: r.get(0)?, name: r.get(1)?, colour: r.get(2)?, tint: r.get(3)? }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// A new label, below the others.
    pub fn create(&mut self, name: &str, colour: &str, tint: &str) -> Result<i64> {
        let name = clean_name(name)?;
        check_colour(colour)?;
        check_tint(tint)?;
        self.name_free(&name, None)?;
        self.copy_today();
        self.db.execute(
            "INSERT INTO label (name, name_key, colour, tint, sort_order)
             VALUES (?1, ?2, ?3, ?4, (SELECT coalesce(max(sort_order), 0) + 1 FROM label))",
            params![name, key(&name), colour.to_lowercase(), tint],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// Changes what is given of a label.
    pub fn update(&mut self, id: i64, name: Option<&str>, colour: Option<&str>, tint: Option<&str>) -> Result<()> {
        let name = name.map(clean_name).transpose()?;
        colour.map(check_colour).transpose()?;
        tint.map(check_tint).transpose()?;
        if let Some(name) = &name {
            self.name_free(name, Some(id))?;
        }
        self.copy_today();
        let changed = self.db.execute(
            "UPDATE label SET name = coalesce(?2, name), name_key = coalesce(?3, name_key),
                 colour = coalesce(?4, colour), tint = coalesce(?5, tint) WHERE id = ?1",
            params![id, name, name.as_deref().map(key), colour.map(str::to_lowercase), tint],
        )?;
        if changed == 0 {
            bail!("that label is gone");
        }
        Ok(())
    }

    /// Puts the labels in the order of `ids`; one not named (made in another window meanwhile) stays below them.
    /// Returns the files with more than one label: which of theirs is the highest may have changed.
    pub fn order(&mut self, ids: &[i64]) -> Result<Vec<FileLabels>> {
        self.copy_today();
        let rest: Vec<i64> = self.labels()?.iter().map(|l| l.id).filter(|id| !ids.contains(id)).collect();
        let tx = self.db.transaction()?;
        for (at, id) in ids.iter().chain(&rest).enumerate() {
            tx.execute("UPDATE label SET sort_order = ?2 WHERE id = ?1", params![id, at as i64 + 1])?;
        }
        tx.commit()?;
        self.files_where("f.id IN (SELECT file_id FROM file_label GROUP BY file_id HAVING count(*) > 1)", [])
    }

    /// Deletes a label, on its files too. Returns those files as they are now.
    pub fn delete(&mut self, id: i64) -> Result<Vec<FileLabels>> {
        self.copy_today();
        let had = self.files_where("f.id IN (SELECT file_id FROM file_label WHERE label_id = ?1)", [id])?;
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM label WHERE id = ?1", [id])?;
        drop_bare(&tx)?;
        tx.commit()?;
        Ok(had.into_iter().map(|f| FileLabels { labels: f.labels.into_iter().filter(|l| *l != id).collect(), ..f }).collect())
    }

    fn name_free(&self, name: &str, but: Option<i64>) -> Result<()> {
        let taken: Option<(i64, String)> = self
            .db
            .query_row("SELECT id, name FROM label WHERE name_key = ?1", [key(name)], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        match taken {
            Some((id, name)) if Some(id) != but => bail!("There is already a label \u{201c}{name}\u{201d}."),
            _ => Ok(()),
        }
    }

    // ----- Files -----

    /// Every file with a label, wherever it is now.
    pub fn files(&self) -> Result<Vec<FileLabels>> {
        self.files_where("1", [])
    }

    fn files_where(&self, which: &str, args: impl rusqlite::Params) -> Result<Vec<FileLabels>> {
        let mut st = self.db.prepare_cached(&format!(
            "SELECT f.path, l.id FROM file f JOIN file_label fl ON fl.file_id = f.id JOIN label l ON l.id = fl.label_id
             WHERE {which} ORDER BY f.path, l.sort_order, l.id"
        ))?;
        let mut rows = st.query(args)?;
        let mut out: Vec<FileLabels> = Vec::new();
        while let Some(r) = rows.next()? {
            let (path, label): (String, i64) = (r.get(0)?, r.get(1)?);
            match out.last_mut() {
                Some(f) if f.path == path => f.labels.push(label),
                _ => out.push(FileLabels { path, labels: vec![label] }),
            }
        }
        Ok(out)
    }

    /// The files that have every one of the labels called so. A name that no label has is an error: "no files" would
    /// not say why.
    pub fn files_with(&self, names: &[String]) -> Result<HashSet<String>> {
        let mut ids = HashSet::new();
        for name in names {
            let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
            let id: Option<i64> = self.db.query_row("SELECT id FROM label WHERE name_key = ?1", [key(&name)], |r| r.get(0)).optional()?;
            ids.insert(id.with_context(|| format!("There is no label \u{201c}{name}\u{201d}. To find that text, put quotes around it: \"label:{name}\"."))?);
        }
        Ok(self.files()?.into_iter().filter(|f| ids.iter().all(|id| f.labels.contains(id))).map(|f| f.path).collect())
    }

    /// A file's labels now, for a window to show: an empty list when it has none.
    fn now(&self, path: &str) -> Result<FileLabels> {
        let found = self.files_where("f.path = ?1", [path])?.pop();
        Ok(found.unwrap_or_else(|| FileLabels { path: path.to_string(), labels: Vec::new() }))
    }

    /// Gives `label` to the files, or takes it from them. Returns them as they are now.
    pub fn assign(&mut self, paths: &[String], label: i64, on: bool) -> Result<Vec<FileLabels>> {
        let known: bool = self.db.query_row("SELECT EXISTS (SELECT 1 FROM label WHERE id = ?1)", [label], |r| r.get(0))?;
        if !known {
            bail!("that label is gone");
        }
        self.copy_today();
        let tx = self.db.transaction()?;
        for path in paths {
            if on {
                let id = row_for(&tx, path)?;
                tx.execute("INSERT OR IGNORE INTO file_label (file_id, label_id) VALUES (?1, ?2)", params![id, label])?;
            } else {
                tx.execute("DELETE FROM file_label WHERE label_id = ?1 AND file_id = (SELECT id FROM file WHERE path = ?2)", params![label, path])?;
            }
        }
        drop_bare(&tx)?;
        tx.commit()?;
        paths.iter().map(|p| self.now(p)).collect()
    }

    /// A file or folder renamed or moved in Kairo: its labels go along, and those of every file below it.
    /// Labels that waited at the new place for a file long gone give way.
    pub fn renamed(&mut self, old: &str, new: &str) -> Result<Vec<FileLabels>> {
        let moves: Vec<(i64, String, String)> =
            self.rows_under(old)?.into_iter().map(|(id, path)| (id, path.clone(), format!("{new}{}", &path[old.len()..]))).collect();
        self.move_rows(moves, false)
    }

    /// A file or folder deleted in Kairo loses its labels.
    pub fn deleted(&mut self, path: &str) -> Result<Vec<FileLabels>> {
        let rows = self.rows_under(path)?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        self.copy_today();
        let tx = self.db.transaction()?;
        for (id, _) in &rows {
            tx.execute("DELETE FROM file WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(rows.into_iter().map(|(_, path)| FileLabels { path, labels: Vec::new() }).collect())
    }

    /// A copy of a file made in Kairo gets its labels.
    pub fn copied(&mut self, from: &str, to: &str) -> Result<Vec<FileLabels>> {
        if self.now(from)?.labels.is_empty() {
            return Ok(Vec::new());
        }
        self.copy_today();
        let tx = self.db.transaction()?;
        let id = row_for(&tx, to)?;
        // The copy is a new file: what waited here for another one is not its own.
        tx.execute("DELETE FROM file_label WHERE file_id = ?1", [id])?;
        tx.execute(
            "INSERT INTO file_label (file_id, label_id)
             SELECT ?1, label_id FROM file_label WHERE file_id = (SELECT id FROM file WHERE path = ?2)",
            params![id, from],
        )?;
        tx.commit()?;
        Ok(vec![self.now(to)?])
    }

    // ----- Files that are not there -----

    /// The labelled files that are not at their place now. Looks at each on the disk.
    pub fn missing(&self) -> Result<Vec<FileLabels>> {
        Ok(self.files()?.into_iter().filter(|f| gone(&f.path)).collect())
    }

    /// The person says where a missing file is now: its labels join those the file there has.
    pub fn found(&mut self, old: &str, new: &str) -> Result<Vec<FileLabels>> {
        if old == new {
            return Ok(Vec::new());
        }
        let id: Option<i64> = self.db.query_row("SELECT id FROM file WHERE path = ?1", [old], |r| r.get(0)).optional()?;
        let id = id.context("that file has no labels any more")?;
        self.move_rows(vec![(id, old.to_string(), new.to_string())], true)
    }

    // ----- Renamed or moved outside Kairo -----

    /// The index has just added or updated the files `seen`. A labelled one is looked at again; one that is a
    /// labelled file under a new name takes its labels along.
    pub fn settle_paths(&mut self, seen: &[String]) -> Result<Vec<FileLabels>> {
        let rows = self.rows()?;
        if rows.is_empty() || seen.is_empty() {
            return Ok(Vec::new());
        }
        let known: HashMap<&str, &Row> = rows.iter().map(|r| (r.path.as_str(), r)).collect();
        let by_mark = by_mark(rows.iter());
        let mut changed: Vec<(i64, Mark)> = Vec::new();
        let mut candidates: Vec<(String, Mark)> = Vec::new();
        for path in seen {
            let Some(mark) = Mark::of(Path::new(path)) else { continue };
            match known.get(path.as_str()) {
                Some(row) if row.mark != Some(mark) => changed.push((row.id, mark)),
                Some(_) => {}
                None if by_mark.contains_key(&mark) => candidates.push((path.clone(), mark)),
                None => {}
            }
        }
        let moves = follow(&by_mark, candidates);
        self.look_again(&changed)?;
        self.move_rows(moves, false)
    }

    /// After a whole scan: every labelled file is looked at, and one that is gone is looked for among the
    /// index's files of its size. At launch this finds what was moved while Kairo was closed.
    pub fn settle_all(&mut self, index: &Connection) -> Result<Vec<FileLabels>> {
        let rows = self.rows()?;
        let mut changed: Vec<(i64, Mark)> = Vec::new();
        let mut missing: Vec<&Row> = Vec::new();
        for row in &rows {
            match Mark::of(Path::new(&row.path)) {
                Some(mark) if row.mark != Some(mark) => changed.push((row.id, mark)),
                Some(_) => {}
                None if row.mark.is_some() && gone(&row.path) => missing.push(row),
                None => {}
            }
        }
        let mut moves = Vec::new();
        if !missing.is_empty() {
            let known: HashSet<&str> = rows.iter().map(|r| r.path.as_str()).collect();
            let by_mark = by_mark(missing.into_iter());
            let sizes: HashSet<i64> = by_mark.keys().map(|m| m.size).collect();
            let sizes = serde_json::to_string(&sizes)?;
            let mut st = index.prepare_cached("SELECT path FROM files WHERE size IN (SELECT value FROM json_each(?1))")?;
            let same_size = st.query_map([sizes], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
            let candidates = same_size
                .into_iter()
                .filter(|p| !known.contains(p.as_str()))
                .filter_map(|p| Mark::of(Path::new(&p)).filter(|m| by_mark.contains_key(m)).map(|m| (p, m)))
                .collect();
            moves = follow(&by_mark, candidates);
        }
        self.look_again(&changed)?;
        self.move_rows(moves, false)
    }

    fn rows(&self) -> Result<Vec<Row>> {
        let mut st = self.db.prepare_cached("SELECT id, path, device, inode, size, born FROM file")?;
        let rows = st.query_map([], |r| {
            let mark: (Option<i64>, Option<i64>, Option<i64>, Option<i64>) = (r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?);
            let mark = match mark {
                (Some(device), Some(inode), Some(size), Some(born)) => Some(Mark { device, inode, size, born }),
                _ => None,
            };
            Ok(Row { id: r.get(0)?, path: r.get(1)?, mark })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn rows_under(&self, path: &str) -> Result<Vec<(i64, String)>> {
        let mut st = self.db.prepare_cached(&format!("SELECT id, path FROM file WHERE {UNDER_PATH}"))?;
        let rows = st.query_map([path], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn look_again(&mut self, changed: &[(i64, Mark)]) -> Result<()> {
        if changed.is_empty() {
            return Ok(());
        }
        let tx = self.db.transaction()?;
        for (id, m) in changed {
            tx.execute(
                "UPDATE file SET device = ?2, inode = ?3, size = ?4, born = ?5, seen_at = unixepoch() WHERE id = ?1",
                params![id, m.device, m.inode, m.size, m.born],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// Gives each row its new path. A row already there goes, its labels joined to the new one's with `join`.
    /// Returns the old paths, without labels now, and the new ones.
    fn move_rows(&mut self, moves: Vec<(i64, String, String)>, join: bool) -> Result<Vec<FileLabels>> {
        if moves.is_empty() {
            return Ok(Vec::new());
        }
        self.copy_today();
        let tx = self.db.transaction()?;
        for (id, _, to) in &moves {
            let there: Option<i64> = tx.query_row("SELECT id FROM file WHERE path = ?1 AND id <> ?2", params![to, id], |r| r.get(0)).optional()?;
            if let Some(there) = there {
                if join {
                    tx.execute("INSERT OR IGNORE INTO file_label (file_id, label_id) SELECT ?1, label_id FROM file_label WHERE file_id = ?2", params![id, there])?;
                }
                tx.execute("DELETE FROM file WHERE id = ?1", [there])?;
            }
            let mark = Mark::of(Path::new(to));
            tx.execute(
                "UPDATE file SET path = ?2, device = ?3, inode = ?4, size = ?5, born = ?6, seen_at = unixepoch() WHERE id = ?1",
                params![id, to, mark.map(|m| m.device), mark.map(|m| m.inode), mark.map(|m| m.size), mark.map(|m| m.born)],
            )?;
        }
        tx.commit()?;
        let mut out = Vec::with_capacity(moves.len() * 2);
        for (_, from, _) in &moves {
            out.push(self.now(from)?);
        }
        for (_, _, to) in &moves {
            out.push(self.now(to)?);
        }
        Ok(out)
    }

    // ----- Daily copies -----

    /// Before the first change of a day, a copy of the labels as they were (`labels-2026-12-29.db`); the last
    /// [`KEEP_COPIES`] stay. One that can't be made is said on stderr and doesn't stop the change.
    fn copy_today(&mut self) {
        let Some(dir) = self.copies.clone() else { return };
        let made = (|| -> Result<()> {
            let today: String = self.db.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?;
            if self.copied.as_ref() == Some(&today) {
                return Ok(());
            }
            copy_to(&self.db, &dir, &today)?;
            self.copied = Some(today);
            Ok(())
        })();
        if let Err(e) = made {
            crate::say_err!("the daily copy of the labels failed: {e}");
        }
    }
}

struct Row {
    id: i64,
    path: String,
    mark: Option<Mark>,
}

fn by_mark<'a>(rows: impl Iterator<Item = &'a Row>) -> HashMap<Mark, Vec<&'a Row>> {
    let mut map: HashMap<Mark, Vec<&Row>> = HashMap::new();
    for row in rows {
        if let Some(m) = row.mark {
            map.entry(m).or_default().push(row);
        }
    }
    map
}

/// Which gone file is which new one: only where one of each has the same mark. Two (a second hard link, say) are not told apart.
fn follow(gone_by_mark: &HashMap<Mark, Vec<&Row>>, candidates: Vec<(String, Mark)>) -> Vec<(i64, String, String)> {
    let mut new: HashMap<Mark, Vec<String>> = HashMap::new();
    for (path, mark) in candidates {
        new.entry(mark).or_default().push(path);
    }
    let mut moves: Vec<(i64, String, String)> = new
        .into_iter()
        .filter_map(|(mark, paths)| match (gone_by_mark.get(&mark).map(Vec::as_slice), paths.as_slice()) {
            // On a disk that ignores case, the old name of `Notes.md` -> `notes.md` still answers.
            (Some([row]), [path]) if gone(&row.path) || key(&row.path) == key(path) => Some((row.id, row.path.clone(), path.clone())),
            _ => None,
        })
        .collect();
    moves.sort();
    moves
}

/// The row of a file about to have a label, with what the disk says of it now.
fn row_for(db: &Connection, path: &str) -> Result<i64> {
    let mark = Mark::of(Path::new(path));
    Ok(db.query_row(
        "INSERT INTO file (path, device, inode, size, born, seen_at) VALUES (?1, ?2, ?3, ?4, ?5, unixepoch())
         ON CONFLICT (path) DO UPDATE SET device = excluded.device, inode = excluded.inode, size = excluded.size, born = excluded.born, seen_at = excluded.seen_at
         RETURNING id",
        params![path, mark.map(|m| m.device), mark.map(|m| m.inode), mark.map(|m| m.size), mark.map(|m| m.born)],
        |r| r.get(0),
    )?)
}

/// Files without a label left are not kept.
fn drop_bare(db: &Connection) -> Result<()> {
    db.execute("DELETE FROM file WHERE id NOT IN (SELECT file_id FROM file_label)", [])?;
    Ok(())
}

/// Names are the same whatever their case.
fn key(name: &str) -> String {
    name.to_lowercase()
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        bail!("A label needs a name.");
    }
    if name.chars().count() > MAX_NAME {
        bail!("A label's name can have {MAX_NAME} characters at most.");
    }
    // `label:"two words"` in the search ends at the quote.
    if name.contains('"') || name.chars().any(char::is_control) {
        bail!("A label's name can't have a double quote in it.");
    }
    Ok(name)
}

fn check_colour(colour: &str) -> Result<()> {
    let hex = colour.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    if !hex {
        bail!("Not a colour: {colour}");
    }
    Ok(())
}

fn check_tint(tint: &str) -> Result<()> {
    if !TINTS.contains(&tint) {
        bail!("Not a tint: {tint}");
    }
    Ok(())
}

fn copy_to(db: &Connection, dir: &Path, today: &str) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let file = dir.join(format!("labels-{today}.db"));
    if !file.exists() {
        // Written under another name first: a copy cut short is never taken for a whole one.
        let tmp = dir.join("labels.db.tmp");
        let _ = std::fs::remove_file(&tmp);
        db.execute("VACUUM INTO ?1", [tmp.to_string_lossy().as_ref()])?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, &file)?;
    }
    let mut copies: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("labels-") && n.ends_with(".db")))
        .collect();
    copies.sort();
    for old in &copies[..copies.len().saturating_sub(KEEP_COPIES)] {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}
