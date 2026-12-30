//! Search across the index: file contents, large logs (streamed), and paths.
//!
//! One matching rule everywhere, the same one the app uses to highlight hits
//! inside an open document:
//!
//! - The query is split on whitespace into terms; `"quoted phrases"` stay one
//!   term, spaces included. Punctuation is kept.
//! - A term matches anywhere — inside a word too ("erial" finds "serial") —
//!   ignoring case. Terms of one or two characters match only at the start of
//!   a word: as fragments they'd match nearly everything.
//! - Options: match case; whole word; regex (the whole query is one regular
//!   expression).
//! - A file matches when every term does, anywhere in it. A large log matches
//!   per line: every term on the same line.
//!
//! `label:name` in a query (outside regex mode) is no term: it narrows the search to the files with that label
//! ([`split_labels`]), and is taken out of the query before the rule applies.
//!
//! The trigram index (schema v5) narrows file contents down to candidates; the
//! rule above is then checked against each candidate's stored text.

use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{anyhow, Result};
use rayon::prelude::*;
use regex::{Regex, RegexBuilder};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::config::IndexConfig;

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

/// Source of a search result — determines which search path produced it.
#[derive(Debug, Clone, Serialize)]
pub enum ResultSource {
    /// Came from the indexed file contents.
    Fts,
    /// Came from on-demand streaming of a large log file.
    Stream,
    /// File/folder name matched the query (no content snippet).
    Path,
}

impl std::fmt::Display for ResultSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ResultSource::Fts    => write!(f, "fts"),
            ResultSource::Stream => write!(f, "stream"),
            ResultSource::Path   => write!(f, "path"),
        }
    }
}

/// A single search hit.
#[derive(Debug, Clone, Serialize)]
pub struct SearchResult {
    /// Absolute file path.
    pub path: String,
    /// The line holding the first hit (shortened around it); empty for path matches.
    pub snippet: String,
    /// Relevance score (higher is better).
    pub score: f64,
    /// Which search path produced this result.
    pub source: ResultSource,
    /// 1-based line of the hit in the file — counted from the start of what
    /// was read, for a log read from its tail.
    pub line: Option<u32>,
    /// Hits within `snippet`, as [start, end) offsets in UTF-16 code units
    /// (JavaScript string indices).
    pub highlights: Vec<[u32; 2]>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchOptions {
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
}

/// What a search found.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SearchOutcome {
    pub results: Vec<SearchResult>,
    /// More files matched than are listed.
    pub truncated: bool,
    /// Large files that were not read, or less of them than usual: there were too many of them.
    pub unread: usize,
}

// ---------------------------------------------------------------------------
// The matching rule
// ---------------------------------------------------------------------------

/// Terms shorter than this match only at the start of a word.
const MIN_FRAGMENT: usize = 3;

/// Split a query into terms: whitespace-separated, `"quoted phrases"` kept whole.
pub fn parse_terms(query: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut rest = query.trim();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('"') {
            // A phrase runs to the closing quote (or to the end, if none yet).
            let (phrase, tail) = match after.find('"') {
                Some(i) => (&after[..i], &after[i + 1..]),
                None => (after, ""),
            };
            if !phrase.trim().is_empty() {
                terms.push(phrase.to_string());
            }
            rest = tail.trim_start();
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            terms.push(rest[..end].to_string());
            rest = rest[end..].trim_start();
        }
    }
    terms
}

/// The labels a query asks for (`label:runbook`, `label:"two words"`), and the query without them. One
/// without a name is text, as in `label: x` of a YAML file.
pub fn split_labels(query: &str) -> (Vec<String>, String) {
    const WORD: &str = "label:";
    let mut names = Vec::new();
    let mut kept: Vec<&str> = Vec::new();
    let mut rest = query.trim();
    // Where a double-quoted part that starts at `at` ends, its closing quote (if any) included.
    let quoted_end = |s: &str, at: usize| s[at + 1..].find('"').map_or(s.len(), |i| at + 1 + i + 1);
    while !rest.is_empty() {
        let is_label = rest.get(..WORD.len()).is_some_and(|w| w.eq_ignore_ascii_case(WORD));
        let end = if rest.starts_with('"') {
            quoted_end(rest, 0)
        } else if is_label && rest[WORD.len()..].starts_with('"') {
            quoted_end(rest, WORD.len())
        } else {
            rest.find(char::is_whitespace).unwrap_or(rest.len())
        };
        let name = if is_label { rest[WORD.len()..end].trim_matches('"').trim() } else { "" };
        if name.is_empty() {
            kept.push(&rest[..end]);
        } else {
            names.push(name.to_string());
        }
        rest = rest[end..].trim_start();
    }
    (names, kept.join(" "))
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The regex for one term (or, in regex mode, the whole query).
fn term_regex(term: &str, opts: &SearchOptions) -> Result<Regex> {
    let mut pattern = if opts.regex { term.to_string() } else { regex::escape(term) };
    let starts_word = term.chars().next().is_some_and(is_word_char);
    let ends_word = term.chars().last().is_some_and(is_word_char);
    if opts.whole_word {
        // \b only where the term itself starts or ends with a word character:
        // "@user" can't be preceded by a word boundary.
        if opts.regex || starts_word {
            pattern = format!(r"\b(?:{pattern})");
        }
        if opts.regex || ends_word {
            pattern = format!(r"(?:{pattern})\b");
        }
    } else if !opts.regex && term.chars().count() < MIN_FRAGMENT && starts_word {
        pattern = format!(r"\b{pattern}");
    }
    RegexBuilder::new(&pattern)
        .case_insensitive(!opts.match_case)
        .multi_line(true)
        .size_limit(1 << 20)
        .build()
        .map_err(|e| anyhow!("Invalid search: {e}"))
}

/// Every term of a query as a regex; all must match.
pub fn query_matchers(query: &str, opts: &SearchOptions) -> Result<Vec<Regex>> {
    if opts.regex {
        let q = query.trim();
        return if q.is_empty() { Ok(Vec::new()) } else { Ok(vec![term_regex(q, opts)?]) };
    }
    parse_terms(query).iter().map(|t| term_regex(t, opts)).collect()
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

/// Search with default options (case-insensitive fragments).
pub fn search(conn: &Connection, query: &str, cfg: &IndexConfig) -> Result<Vec<SearchResult>> {
    Ok(search_with(conn, query, &SearchOptions::default(), cfg, &|| false)?.results)
}

/// Search file contents, large logs and paths; give up on the slow parts as
/// soon as `cancelled` returns true (a newer query has made this one moot).
pub fn search_with(
    conn: &Connection,
    query: &str,
    opts: &SearchOptions,
    cfg: &IndexConfig,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<SearchOutcome> {
    search_in(conn, query, opts, None, cfg, cancelled)
}

/// Files narrowed to: those with the labels a query asks for.
pub type Only<'a> = Option<&'a HashSet<String>>;

/// As [`search_with`], among the files `only` when given. The query has no labels in it any more; an empty one lists
/// the files themselves, newest first.
pub fn search_in(
    conn: &Connection,
    query: &str,
    opts: &SearchOptions,
    only: Only,
    cfg: &IndexConfig,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<SearchOutcome> {
    let matchers = query_matchers(query, opts)?;
    if matchers.is_empty() {
        return match only {
            Some(only) => list_files(conn, only),
            None => Ok(SearchOutcome::default()),
        };
    }
    let terms = if opts.regex { Vec::new() } else { parse_terms(query) };

    let (mut results, truncated) = search_contents(conn, &terms, &matchers, opts, only, cancelled)?;
    let (streamed, unread) = search_streaming(conn, &matchers, cfg, only, cancelled)?;
    results.extend(streamed);

    // Path matches only for files not already surfaced by their contents.
    let content_paths: HashSet<String> = results.iter().map(|r| r.path.clone()).collect();
    for r in search_path(conn, &matchers, only)? {
        if !content_paths.contains(&r.path) {
            results.push(r);
        }
    }

    results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    Ok(SearchOutcome { results, truncated, unread })
}

/// Most files listed for a label alone: no text is read for them.
const MAX_LISTED: usize = 2000;

/// The indexed files among `only`, newest first.
fn list_files(conn: &Connection, only: &HashSet<String>) -> Result<SearchOutcome> {
    let mut stmt = conn.prepare_cached("SELECT path FROM files WHERE path IN (SELECT value FROM json_each(?1)) ORDER BY mtime DESC, path")?;
    let paths = stmt.query_map([serde_json::to_string(only)?], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    let truncated = paths.len() > MAX_LISTED;
    let results = paths
        .into_iter()
        .take(MAX_LISTED)
        .map(|path| SearchResult { path, snippet: String::new(), score: 1.0, source: ResultSource::Path, line: None, highlights: Vec::new() })
        .collect();
    Ok(SearchOutcome { results, truncated, unread: 0 })
}

// ---------------------------------------------------------------------------
// File contents
// ---------------------------------------------------------------------------

/// Most files listed per query.
const MAX_FILES: usize = 200;
/// Matching files collected (newest first) before ranking; beyond this the
/// list is marked truncated rather than checking every last candidate.
const MAX_MATCHED: usize = 1000;

/// Candidate files for the content search, newest first: a superset of the
/// matches, which the check against each file's text then settles.
pub(crate) fn candidates(conn: &Connection, terms: &[String], opts: &SearchOptions) -> Result<Vec<(i64, String)>> {
    let long: Vec<&String> = terms.iter().filter(|t| t.chars().count() >= MIN_FRAGMENT).collect();
    let sql_all = "SELECT f.id, f.path FROM files f WHERE f.id IN (SELECT rowid FROM file_index) \
                   ORDER BY f.mtime DESC";

    let collect = |sql: &str, arg: Option<&str>| -> Result<Vec<(i64, String)>> {
        let mut stmt = conn.prepare(sql)?;
        let map = |r: &rusqlite::Row| Ok((r.get(0)?, r.get(1)?));
        let rows: Vec<(i64, String)> = match arg {
            Some(a) => stmt.query_map([a], map)?.filter_map(|r| r.ok()).collect(),
            None => stmt.query_map([], map)?.filter_map(|r| r.ok()).collect(),
        };
        Ok(rows)
    };

    // A regex has no literal to look up: check every file.
    if opts.regex {
        return collect(sql_all, None);
    }
    if !long.is_empty() && crate::db::substring_index_ready(conn) {
        // Every trigram of every long term must be present.
        let mut grams: Vec<String> = Vec::new();
        for t in &long {
            let chars: Vec<char> = t.chars().collect();
            for w in chars.windows(3) {
                let g: String = w.iter().collect();
                let quoted = format!("\"{}\"", g.replace('"', "\"\""));
                if !grams.contains(&quoted) {
                    grams.push(quoted);
                }
            }
        }
        grams.truncate(64); // plenty to narrow down; keeps the query small
        let sql = "SELECT f.id, f.path FROM files f WHERE f.id IN \
                   (SELECT rowid FROM file_trigram WHERE file_trigram MATCH ?1) ORDER BY f.mtime DESC";
        return collect(sql, Some(&grams.join(" AND ")));
    }
    if long.is_empty() && terms.iter().all(|t| t.chars().all(is_word_char)) {
        // Only short terms, which match at a word start: the word index answers.
        let q: Vec<String> = terms.iter().map(|t| format!("\"{t}\"*")).collect();
        let sql = "SELECT f.id, f.path FROM files f WHERE f.id IN \
                   (SELECT rowid FROM file_index WHERE file_index MATCH ?1) ORDER BY f.mtime DESC";
        return collect(sql, Some(&q.join(" ")));
    }
    // The substring index is still being built (or the terms give it nothing
    // to go on): check everything.
    collect(sql_all, None)
}

fn search_contents(
    conn: &Connection,
    terms: &[String],
    matchers: &[Regex],
    opts: &SearchOptions,
    only: Only,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<(Vec<SearchResult>, bool)> {
    let mut candidates = candidates(conn, terms, opts)?;
    if let Some(only) = only {
        candidates.retain(|(_, path)| only.contains(path));
    }
    let mut found = Vec::new();
    let mut truncated = false;
    crate::text::for_each_chunk(
        conn,
        &candidates,
        |(id, _)| *id,
        |_, text| if cancelled() { None } else { check_document(&text, matchers) },
        |(_, path), hit| {
            if cancelled() {
                return false;
            }
            if let Some(hit) = hit {
                if found.len() >= MAX_MATCHED {
                    truncated = true;
                    return false;
                }
                found.push(SearchResult { path: path.clone(), ..hit });
            }
            true
        },
    )?;
    found.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    if found.len() > MAX_FILES {
        truncated = true;
        found.truncate(MAX_FILES);
    }
    Ok((found, truncated))
}

/// Does `text` match every matcher? If so: a result (without its path) with
/// the first hit's line as the snippet, scored by how often the terms occur.
fn check_document(text: &str, matchers: &[Regex]) -> Option<SearchResult> {
    let mut first: Option<regex::Match> = None;
    let mut count = 0usize;
    for m in matchers {
        let mut hits = m.find_iter(text).filter(|h| !h.is_empty());
        let h = hits.next()?;
        count += 1 + hits.take(48).count();
        if first.is_none_or(|f| h.start() < f.start()) {
            first = Some(h);
        }
    }
    let first = first?;
    let (snippet, highlights, line) = snippet_at(text, first.start(), matchers);
    // More occurrences rank higher; long files are discounted a little.
    let length_discount = (1.0 + text.len() as f64 / 20_000.0).ln_1p().max(0.5);
    Some(SearchResult {
        path: String::new(),
        snippet,
        score: count as f64 / length_discount,
        source: ResultSource::Fts,
        line: Some(line),
        highlights,
    })
}

/// Length of the snippet shown under a result, in characters.
const SNIPPET_CHARS: usize = 140;

/// The line holding byte offset `at`, shortened around it, with every hit in
/// it marked; plus its 1-based line number.
fn snippet_at(text: &str, at: usize, matchers: &[Regex]) -> (String, Vec<[u32; 2]>, u32) {
    let bytes = text.as_bytes();
    let start = memchr::memrchr(b'\n', &bytes[..at]).map_or(0, |i| i + 1);
    let end = memchr::memchr(b'\n', &bytes[at..]).map_or(text.len(), |i| at + i);
    let line_no = memchr::memchr_iter(b'\n', &bytes[..start]).count() as u32 + 1;
    let line = text[start..end].trim_end_matches('\r');

    // A window of the line around the hit, on character boundaries.
    let hit = at - start;
    let char_starts: Vec<usize> = line.char_indices().map(|(i, _)| i).chain([line.len()]).collect();
    let total_chars = char_starts.len() - 1;
    let hit_char = char_starts.partition_point(|&i| i < hit).min(total_chars);
    let from_char = hit_char.saturating_sub(SNIPPET_CHARS / 3);
    let to_char = (from_char + SNIPPET_CHARS).min(total_chars);
    let window = &line[char_starts[from_char]..char_starts[to_char]];
    let body = window.trim_start();

    let mut marks: Vec<[u32; 2]> = Vec::new();
    for m in matchers {
        for h in m.find_iter(body).filter(|h| !h.is_empty()) {
            let s = body[..h.start()].encode_utf16().count() as u32;
            let e = s + body[h.start()..h.end()].encode_utf16().count() as u32;
            marks.push([s, e]);
        }
    }
    marks.sort();
    // Overlapping hits of different terms become one mark.
    let mut merged: Vec<[u32; 2]> = Vec::new();
    for m in marks {
        match merged.last_mut() {
            Some(last) if m[0] <= last[1] => last[1] = last[1].max(m[1]),
            _ => merged.push(m),
        }
    }
    let mut snippet = String::with_capacity(body.len() + 6);
    if from_char > 0 {
        snippet.push('…');
        for m in &mut merged {
            m[0] += 1;
            m[1] += 1;
        }
    }
    snippet.push_str(body);
    if to_char < total_chars {
        snippet.push('…');
    }
    (snippet, merged, line_no)
}

// ---------------------------------------------------------------------------
// Path / name search
// ---------------------------------------------------------------------------

/// Most path (name) matches returned for one query.
const PATH_LIMIT: usize = 200;

/// Files whose path matches every term. One result per file with an empty
/// snippet (the tree shows the filename; no excerpt needed).
fn search_path(conn: &Connection, matchers: &[Regex], only: Only) -> Result<Vec<SearchResult>> {
    let mut stmt = conn.prepare_cached("SELECT path FROM files ORDER BY path")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut out = Vec::new();
    for path in rows.filter_map(|r| r.ok()) {
        if only.is_none_or(|o| o.contains(&path)) && matchers.iter().all(|m| m.is_match(&path)) {
            out.push(SearchResult {
                path,
                snippet: String::new(),
                score: 1.2, // below strong content hits but above weak ones
                source: ResultSource::Path,
                line: None,
                highlights: Vec::new(),
            });
            if out.len() >= PATH_LIMIT {
                break;
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Streaming path (large files)
// ---------------------------------------------------------------------------

/// Total bytes one query may read across all large files. Bounds a query's
/// cost however many logs there are; the most recently modified are read first,
/// since that is usually what a log search is after.
const STREAM_BUDGET_BYTES: u64 = 256 * 1024 * 1024;

/// Most hits reported per log file.
const STREAM_HITS_PER_FILE: usize = 20;

/// The files the index keeps no text for because of their size, logs or not, newest first. An
/// Excel file is not one of them: the index has its cells whatever its size.
pub(crate) fn large_files(conn: &Connection, cfg: &IndexConfig) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT path FROM files WHERE file_kind IN ('log', 'note', 'config') AND size > ?1 ORDER BY mtime DESC",
    )?;
    let rows = stmt.query_map([cfg.log_threshold_bytes], |row| row.get::<_, String>(0))?;
    Ok(rows.filter_map(|r| r.ok()).filter(|p| !crate::workbook::is_workbook(std::path::Path::new(p))).collect())
}

fn search_streaming(
    conn: &Connection,
    matchers: &[Regex],
    cfg: &IndexConfig,
    only: Only,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<(Vec<SearchResult>, usize)> {
    let mut large = large_files(conn, cfg)?;
    if let Some(only) = only {
        large.retain(|path| only.contains(path));
    }
    if large.is_empty() {
        return Ok((Vec::new(), 0));
    }

    // Spend the byte budget newest-first. Sizes come from the files themselves,
    // not the index, so a log rotated since it was indexed is read correctly.
    let sizes = large.into_iter().filter_map(|p| std::fs::metadata(&p).ok().map(|m| (p, m.len()))).collect();
    let (chosen, unread) = spend(sizes, cfg.stream_tail_bytes, STREAM_BUDGET_BYTES);

    let results: Vec<SearchResult> = chosen
        .par_iter()
        .flat_map(|(path, take)| {
            if cancelled() {
                return Vec::new();
            }
            scan_log_file(path, *take, matchers, cancelled).unwrap_or_default()
        })
        .collect();

    Ok((results, unread))
}

/// How much of each file is read, in order: its last `tail` bytes, until `budget` is spent. And how
/// many got less than that, or nothing.
fn spend(sizes: Vec<(String, u64)>, tail: u64, mut budget: u64) -> (Vec<(String, u64)>, usize) {
    let mut chosen = Vec::new();
    let mut short = 0;
    for (path, size) in sizes {
        let want = size.min(tail);
        let take = want.min(budget);
        budget -= take;
        short += usize::from(take < want);
        if take > 0 {
            chosen.push((path, take));
        }
    }
    (chosen, short)
}

/// Read the last `take` bytes of a log file and return the lines matching
/// every matcher.
fn scan_log_file(
    path: &str,
    take: u64,
    matchers: &[Regex],
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<SearchResult>> {
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    if size > take {
        let tail = i64::try_from(take).unwrap_or(i64::MAX);
        f.seek(SeekFrom::End(-tail))?;
    }
    let mut buf = Vec::with_capacity(take as usize);
    f.take(take).read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    let bytes = text.as_bytes();

    let mut hits = Vec::new();
    let mut line_no = 1usize; // counted from the start of what was read
    let mut counted_to = 0usize;
    let mut next_line_start = 0usize;
    // Find the first term, then check the others within the same line.
    for m in matchers[0].find_iter(&text) {
        if m.start() < next_line_start || m.is_empty() {
            continue; // already handled this line
        }
        let start = memchr::memrchr(b'\n', &bytes[..m.start()]).map_or(0, |i| i + 1);
        let end = memchr::memchr(b'\n', &bytes[m.end()..]).map_or(text.len(), |i| m.end() + i);
        next_line_start = end + 1;
        let line = &text[start..end];
        if !matchers[1..].iter().all(|t| t.is_match(line)) {
            continue;
        }
        line_no += memchr::memchr_iter(b'\n', &bytes[counted_to..start]).count();
        counted_to = start;
        let (snippet, highlights, _) = snippet_at(line, m.start() - start, matchers);
        // A small density bonus for shorter lines.
        let density_bonus = 1.0 / (1.0 + line.len() as f64 / 120.0);
        hits.push(SearchResult {
            path: path.to_string(),
            snippet,
            score: 0.8 + 0.2 * density_bonus,
            source: ResultSource::Stream,
            line: Some(line_no as u32),
            highlights,
        });
        // Cap per-file streaming hits to avoid flooding output.
        if hits.len() >= STREAM_HITS_PER_FILE || cancelled() {
            break;
        }
    }

    Ok(hits)
}

/// A generation counter for callers that cancel superseded searches: bump it
/// for each new query and pass `cancelled = || current() != mine`.
pub struct SearchGeneration(AtomicU64);

impl SearchGeneration {
    pub const fn new() -> Self {
        SearchGeneration(AtomicU64::new(0))
    }
    /// Start a new search; returns its generation.
    pub fn next(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }
    pub fn current(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

impl Default for SearchGeneration {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_large_files_that_are_not_read_are_counted() {
        let sizes = |s: &[u64]| s.iter().enumerate().map(|(i, n)| (i.to_string(), *n)).collect::<Vec<_>>();
        // Whole, then by its end only (as set), then what is left of the budget, then none.
        let (chosen, left) = spend(sizes(&[10, 500, 60, 5]), 100, 150);
        assert_eq!(chosen, [("0".into(), 10), ("1".into(), 100), ("2".into(), 40)]);
        assert_eq!(left, 2);
        assert_eq!(spend(sizes(&[10, 20]), 100, 150).1, 0);
    }

    #[test]
    fn parses_terms_and_phrases() {
        assert_eq!(parse_terms(r#"  error "connection refused"  db "#), vec!["error", "connection refused", "db"]);
        assert_eq!(parse_terms(r#""unterminated phrase"#), vec!["unterminated phrase"]);
        assert_eq!(parse_terms("user@example.com foo(bar)"), vec!["user@example.com", "foo(bar)"]);
    }

    fn matches(q: &str, opts: SearchOptions, text: &str) -> bool {
        query_matchers(q, &opts).unwrap().iter().all(|m| m.is_match(text))
    }

    #[test]
    fn the_matching_rule() {
        let d = SearchOptions::default();
        assert!(matches("erial.tools", d, "from serial.tools import x"));
        assert!(matches("ERIAL", d, "serial"));
        assert!(matches("\"refused by\"", d, "connection refused by peer"));
        assert!(!matches("\"refused by\"", d, "refused, by"));
        assert!(matches("user@example.com", d, "mail user@example.com now"));
        // Short terms: word starts only.
        assert!(matches("go", d, "let's go"));
        assert!(!matches("go", d, "algorithm"));
        // Options.
        let case = SearchOptions { match_case: true, ..d };
        assert!(!matches("Serial", case, "serial"));
        let word = SearchOptions { whole_word: true, ..d };
        assert!(!matches("log", word, "catalog"));
        assert!(matches("log", word, "the log file"));
        assert!(matches("@user", word, "ping @user now"));
        let re = SearchOptions { regex: true, ..d };
        assert!(matches(r"err(or)?\s+\d{3}", re, "Error 500"));
        assert!(query_matchers("(unclosed", &re).is_err());
    }

    #[test]
    fn snippet_marks_hits_in_utf16_offsets() {
        let text = "first line\nsome text with 🙂 erial match here\nlast";
        let m = query_matchers("erial", &SearchOptions::default()).unwrap();
        let at = text.find("erial").unwrap();
        let (snippet, marks, line) = snippet_at(text, at, &m);
        assert_eq!(line, 2);
        let utf16: Vec<u16> = snippet.encode_utf16().collect();
        let [s, e] = marks[0];
        assert_eq!(String::from_utf16(&utf16[s as usize..e as usize]).unwrap(), "erial");
    }
}
