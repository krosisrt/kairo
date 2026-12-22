//! The indexed files' text, stored compressed (schema v9).
//!
//! The full-text tables only say which files may match; every match is checked
//! against the text itself, read from `file_text`: one zstd frame per file. On
//! 1 GB of notes, code and JSON that is 15% of the size, unpacked at more than
//! 1 GB/s per core (2026-12-22), on several cores at once (see `for_each_chunk`).
//!
//! Until an older database has been converted (`indexer::rebuild_word_index`),
//! a file's text may still be in `file_index`, where it used to live.

use anyhow::Result;
use rayon::prelude::*;
use rusqlite::{Connection, OptionalExtension};

/// `size` comes before `data`, so reading it never touches the text's pages.
pub const TABLE_SQL: &str = "
    CREATE TABLE IF NOT EXISTS file_text (
        file_id INTEGER PRIMARY KEY,
        size    INTEGER NOT NULL,
        data    BLOB NOT NULL
    );";

/// Level 3: 15% of the size; 9 saves two points more and takes five times as long.
const LEVEL: i32 = 3;

/// A chunk ends at this many files, or this much text.
const CHUNK_FILES: usize = 256;
const CHUNK_BYTES: usize = 32 * 1024 * 1024;
/// The first chunk is small, so a common word answers at once.
const FIRST_CHUNK_FILES: usize = 32;

pub fn pack(text: &str) -> Result<Vec<u8>> {
    Ok(zstd::bulk::compress(text.as_bytes(), LEVEL)?)
}

/// A text as stored.
pub enum Stored {
    Packed { size: usize, data: Vec<u8> },
    /// From a database not converted yet.
    Plain(String),
}

impl Stored {
    fn size(&self) -> usize {
        match self {
            Stored::Packed { size, .. } => *size,
            Stored::Plain(t) => t.len(),
        }
    }

    pub fn unpack(self) -> Option<String> {
        match self {
            Stored::Packed { size, data } => String::from_utf8(zstd::bulk::decompress(&data, size).ok()?).ok(),
            Stored::Plain(t) => Some(t),
        }
    }
}

/// Store a file's text, replacing what it had.
pub fn put(conn: &Connection, id: i64, size: usize, data: &[u8]) -> Result<()> {
    conn.prepare_cached("INSERT OR REPLACE INTO file_text (file_id, size, data) VALUES (?1, ?2, ?3)")?
        .execute(rusqlite::params![id, size as i64, data])?;
    Ok(())
}

pub fn remove(conn: &Connection, id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM file_text WHERE file_id = ?1")?.execute([id])?;
    Ok(())
}

/// A file's text as stored; None when it has none (a large log, a secret).
pub fn stored(conn: &Connection, id: i64) -> Result<Option<Stored>> {
    let packed = conn
        .prepare_cached("SELECT size, data FROM file_text WHERE file_id = ?1")?
        .query_row([id], |r| Ok(Stored::Packed { size: r.get::<_, i64>(0)? as usize, data: r.get(1)? }))
        .optional()?;
    if packed.is_some() || crate::db::word_index_ready(conn) {
        return Ok(packed);
    }
    let plain: Option<Option<String>> = conn
        .prepare_cached("SELECT content FROM file_index WHERE rowid = ?1")?
        .query_row([id], |r| r.get(0))
        .optional()?;
    Ok(plain.flatten().map(Stored::Plain))
}

/// A file's text; None when it has none.
pub fn get(conn: &Connection, id: i64) -> Result<Option<String>> {
    Ok(stored(conn, id)?.and_then(Stored::unpack))
}

/// Go through the texts of `files` in order, a chunk at a time: read here,
/// unpacked and given to `check` on every core, and the results handed to
/// `take` in order. `take` returns whether to go on. A file without a text is
/// skipped. The connection can't be shared between threads, hence the split.
pub fn for_each_chunk<F: Sync, R: Send>(
    conn: &Connection,
    files: &[F],
    id_of: impl Fn(&F) -> i64,
    check: impl Fn(&F, String) -> R + Sync,
    mut take: impl FnMut(&F, R) -> bool,
) -> Result<()> {
    let mut at = 0;
    let mut limit = FIRST_CHUNK_FILES;
    while at < files.len() {
        let mut chunk: Vec<(&F, Stored)> = Vec::new();
        let mut bytes = 0;
        while at < files.len() && chunk.len() < limit && bytes < CHUNK_BYTES {
            let f = &files[at];
            at += 1;
            if let Some(s) = stored(conn, id_of(f))? {
                bytes += s.size();
                chunk.push((f, s));
            }
        }
        limit = CHUNK_FILES;
        let done: Vec<(&F, R)> =
            chunk.into_par_iter().filter_map(|(f, s)| Some((f, check(f, s.unpack()?)))).collect();
        for (f, r) in done {
            if !take(f, r) {
                return Ok(());
            }
        }
    }
    Ok(())
}
