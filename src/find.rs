//! Find All: every hit of a query in a set of documents, with its line, column
//! and context — what the Find & Replace view lists and its report holds.
//!
//! The matching rule is the search's ([`crate::search`]): a document matches
//! when every term occurs in it, and its hits are every occurrence of any
//! term, overlaps merged (so the hits are exactly what the editor highlights).
//! Large logs, which the index keeps no text for, match per line, as in the
//! search: every term on the same line.
//!
//! Memory is bounded however much matches: at most [`MAX_HITS`] hits are kept
//! (and [`PER_FILE_HITS`] per file), each line cut to [`LINE_CHARS`]; beyond
//! that, files and hits are still counted.

use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{anyhow, Result};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use regex::Regex;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::config::IndexConfig;
use crate::search::{candidates, parse_terms, query_matchers, SearchOptions};
use crate::syntax_scope::{self, SyntaxScope};
use crate::log_filter::{self, Level, LogFilter};

/// Hits kept for one search, in all.
pub const MAX_HITS: usize = 20_000;
/// Hits kept per file.
pub const PER_FILE_HITS: usize = 500;
/// A hit's line is cut to about this many characters around the hit.
pub const LINE_CHARS: usize = 240;
/// Context lines are cut to this many characters.
const CONTEXT_CHARS: usize = 200;
/// Most context lines either side of a hit.
pub const MAX_CONTEXT: u8 = 5;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FindRequest {
    pub query: String,
    pub options: SearchOptions,
    /// Comma-separated patterns a file's path must match (any of them); empty = every file.
    pub include: String,
    /// Comma-separated patterns that leave a file out.
    pub exclude: String,
    /// Lines of context either side of each hit (0–5).
    pub context_lines: u8,
    /// Read large files whole, not only their last `stream_tail` bytes.
    pub full_log_scan: bool,
    /// Folder on disk: search what `.gitignore` and `.ignore` leave out too.
    pub no_ignore: bool,
    /// Folder on disk: search hidden files and folders too.
    pub hidden: bool,
    /// Folder on disk: skip files larger than this many MB (0 = 500).
    pub max_file_mb: u32,
    /// Only hits in code, in comments (and prose), or in strings.
    pub syntax: SyntaxScope,
    /// Logs only: lines at this level or above.
    pub log_level: Level,
    /// Logs only: lines from / until this time ("2026-11-13 14:32"; empty = open).
    pub log_since: String,
    pub log_until: String,
    /// The labels the query asked for, taken out of it by `find_start`, and the files that have them all.
    #[serde(skip)]
    pub labels: Vec<String>,
    #[serde(skip)]
    pub only: Option<Arc<HashSet<String>>>,
}

impl FindRequest {
    /// Which files it looks at.
    fn filter(&self, roots: &[String]) -> Result<PathFilter> {
        let mut filter = PathFilter::new(&self.include, &self.exclude, roots)?;
        filter.only = self.only.clone();
        Ok(filter)
    }

    /// The request's log filter (errors in the times are reported by `find_start`).
    pub fn log_filter(&self) -> Result<LogFilter, String> {
        LogFilter::new(self.log_level, &self.log_since, &self.log_until)
    }
}

/// One hit.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    /// From 1.
    pub line: u32,
    /// From 0, in UTF-16 units (JavaScript string indices) within the whole line.
    pub col: u32,
    /// Length in UTF-16 units, up to the end of the line for a hit that spans lines.
    pub len: u32,
    /// The line, cut around the hit when long (`…` marks a cut).
    pub text: String,
    /// The hit within `text`, as [start, end) in UTF-16 units.
    pub mark: [u32; 2],
    /// `text` is a cut of a long line, not the whole line (so it can't be edited in the results).
    pub cut: bool,
    /// Context lines before and after (cut when long).
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileSource {
    /// The index's copy of the file.
    Index,
    /// A large log, read from disk.
    Log,
    /// An open document, unsaved edits included.
    Open,
    /// A file in a folder on disk, read directly (not indexed).
    Disk,
}

/// The hits in one file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHits {
    pub path: String,
    pub source: FileSource,
    /// Hits kept (see [`MAX_HITS`], [`PER_FILE_HITS`]).
    pub hits: Vec<Hit>,
    /// Hits found, kept or not.
    pub total: usize,
    /// Why the file was only partly searched (the tail of a large log), if it was.
    pub partial: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindStats {
    pub files_searched: usize,
    pub files_matched: usize,
    /// Hits found, kept or not.
    pub hits: usize,
    /// Some hits found were not kept.
    pub truncated: bool,
    pub cancelled: bool,
    pub elapsed_ms: u64,
    /// Folder on disk: files left out as binary or too large.
    pub skipped: usize,
    /// Folder on disk: bytes read so far.
    pub bytes_read: u64,
    /// Files left out because Kairo can't tell their code from their comments
    /// (only with a syntax filter set).
    pub no_syntax: usize,
    /// Files left out because they aren't logs (only with a log filter set).
    pub not_logs: usize,
}

/// A document given by the caller (an open buffer).
#[derive(Debug, Clone, Deserialize)]
pub struct Doc {
    pub path: String,
    pub text: String,
}

// ---------------------------------------------------------------------------
// Include / exclude
// ---------------------------------------------------------------------------

/// Include and exclude patterns, matched against a path relative to the indexed
/// folder holding it (or the whole path, for a file outside them).
///
/// A pattern without a `/` matches a name anywhere — `*.yml`, `archive` —
/// including a folder of that name and everything in it. One with a `/` is
/// relative to the indexed folder: `deploy/**`, `src/*.rs`.
pub struct PathFilter {
    include: Option<GlobSet>,
    exclude: Option<GlobSet>,
    /// Narrowed to these files, by labels.
    only: Option<Arc<HashSet<String>>>,
    roots: Vec<String>,
}

fn glob_set(list: &str) -> Result<Option<GlobSet>> {
    let mut b = GlobSetBuilder::new();
    let mut any = false;
    for raw in list.split(',') {
        let p = raw.trim().trim_start_matches("./").trim_end_matches('/');
        if p.is_empty() {
            continue;
        }
        let forms = if p.contains('/') {
            vec![p.trim_start_matches('/').to_string(), format!("{}/**", p.trim_start_matches('/'))]
        } else {
            vec![format!("**/{p}"), format!("**/{p}/**")]
        };
        for f in forms {
            let g = GlobBuilder::new(&f)
                .literal_separator(true)
                .build()
                .map_err(|e| anyhow!("Invalid pattern “{p}”: {}", e.kind()))?;
            b.add(g);
        }
        any = true;
    }
    if !any {
        return Ok(None);
    }
    Ok(Some(b.build().map_err(|e| anyhow!("Invalid pattern: {e}"))?))
}

impl PathFilter {
    pub fn new(include: &str, exclude: &str, roots: &[String]) -> Result<Self> {
        let mut roots: Vec<String> = roots.iter().map(|r| r.trim_end_matches('/').to_string()).collect();
        // The deepest folder first, for nested indexed folders.
        roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
        Ok(PathFilter { include: glob_set(include)?, exclude: glob_set(exclude)?, only: None, roots })
    }

    /// `path` relative to the indexed folder holding it.
    pub fn relative<'a>(&self, path: &'a str) -> &'a str {
        for r in &self.roots {
            if let Some(rest) = path.strip_prefix(r.as_str()).and_then(|s| s.strip_prefix('/')) {
                return rest;
            }
        }
        path
    }

    pub fn allows(&self, path: &str) -> bool {
        if self.only.as_ref().is_some_and(|o| !o.contains(path)) {
            return false;
        }
        let rel = self.relative(path);
        if let Some(inc) = &self.include {
            if !inc.is_match(rel) && !inc.is_match(path) {
                return false;
            }
        }
        if let Some(exc) = &self.exclude {
            if exc.is_match(rel) || exc.is_match(path) {
                return false;
            }
        }
        true
    }
}

// ---------------------------------------------------------------------------
// Hits in a text
// ---------------------------------------------------------------------------

fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

/// `line` cut to about `LINE_CHARS` around the byte range [from, to), and that
/// range's place in what is returned (UTF-16).
fn cut_around(line: &str, from: usize, to: usize) -> (String, [u32; 2]) {
    let from = from.min(line.len());
    let to = to.clamp(from, line.len());
    if line.chars().count() <= LINE_CHARS {
        let s = utf16_len(&line[..from]);
        return (line.to_string(), [s, s + utf16_len(&line[from..to])]);
    }
    let starts: Vec<usize> = line.char_indices().map(|(i, _)| i).chain([line.len()]).collect();
    let total = starts.len() - 1;
    let hit_char = starts.partition_point(|&i| i < from);
    let first = hit_char.saturating_sub(LINE_CHARS / 3);
    let last = (first + LINE_CHARS).min(total);
    let mut out = String::new();
    if first > 0 {
        out.push('…');
    }
    let start_b = starts[first];
    let end_b = starts[last];
    out.push_str(&line[start_b..end_b]);
    if last < total {
        out.push('…');
    }
    let lead = u32::from(first > 0);
    let s = lead + utf16_len(&line[start_b..from.max(start_b)]);
    let e = s + utf16_len(&line[from.max(start_b)..to.min(end_b).max(from.max(start_b))]);
    (out, [s, e])
}

fn cut_context(line: &str) -> String {
    let line = line.trim_end_matches('\r');
    match line.char_indices().nth(CONTEXT_CHARS) {
        Some((i, _)) => format!("{}…", &line[..i]),
        None => line.to_string(),
    }
}

/// Every hit of `matchers` in `text` — if all of them occur — sorted, overlaps
/// merged, as byte ranges.
pub fn hit_ranges(text: &str, matchers: &[Regex]) -> Vec<(usize, usize)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    for m in matchers {
        let before = found.len();
        found.extend(m.find_iter(text).filter(|h| !h.is_empty()).map(|h| (h.start(), h.end())));
        if found.len() == before {
            return Vec::new(); // a term that doesn't occur: no match
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(found.len());
    for (s, e) in found {
        match merged.last_mut() {
            Some(last) if s < last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    merged
}

/// The hits in a whole document: at most `keep` of them, each with `context`
/// lines either side. Returns them and how many there were in all.
pub fn hits_in_text(text: &str, matchers: &[Regex], context: usize, keep: usize) -> (Vec<Hit>, usize) {
    hits_for_ranges(text, &hit_ranges(text, matchers), context, keep)
}

/// Why a file was left out of a search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    /// A syntax scope is set and Kairo can't tell this file's parts apart.
    NoSyntax,
    /// A log filter is set and this isn't a log.
    NotLog,
}

/// The hit ranges of a document, kept to the request's syntax scope and log
/// filter (or why the file is left out).
pub fn doc_ranges(
    path: &str,
    text: &str,
    matchers: &[Regex],
    scope: SyntaxScope,
    logs: &LogFilter,
) -> Result<Vec<(usize, usize)>, Leave> {
    if logs.is_active() && !log_filter::is_log(path) {
        return Err(Leave::NotLog);
    }
    let ranges = syntax_scope::filter(path, text, hit_ranges(text, matchers), scope).ok_or(Leave::NoSyntax)?;
    Ok(if logs.is_active() { log_filter::filter_ranges(text, ranges, logs) } else { ranges })
}

/// [`hits_in_text`] with a syntax scope and a log filter.
pub fn hits_in_doc(
    path: &str,
    text: &str,
    matchers: &[Regex],
    scope: SyntaxScope,
    logs: &LogFilter,
    context: usize,
    keep: usize,
) -> Result<(Vec<Hit>, usize), Leave> {
    Ok(hits_for_ranges(text, &doc_ranges(path, text, matchers, scope, logs)?, context, keep))
}

impl FindStats {
    fn leave(&mut self, why: Leave) {
        match why {
            Leave::NoSyntax => self.no_syntax += 1,
            Leave::NotLog => self.not_logs += 1,
        }
    }
}

fn hits_for_ranges(text: &str, ranges: &[(usize, usize)], context: usize, keep: usize) -> (Vec<Hit>, usize) {
    let total = ranges.len();
    let bytes = text.as_bytes();
    let mut hits = Vec::with_capacity(total.min(keep));
    let mut line_no = 1u32;
    let mut counted_to = 0usize;
    for &(start, end) in ranges.iter().take(keep) {
        line_no += memchr::memchr_iter(b'\n', &bytes[counted_to..start]).count() as u32;
        counted_to = start;
        let ls = memchr::memrchr(b'\n', &bytes[..start]).map_or(0, |i| i + 1);
        let le = memchr::memchr(b'\n', &bytes[start..]).map_or(text.len(), |i| start + i);
        let line = text[ls..le].trim_end_matches('\r');
        let (cut, mark) = cut_around(line, start - ls, end.min(ls + line.len()) - ls);

        let mut before = Vec::new();
        let mut at = ls;
        for _ in 0..context {
            if at == 0 {
                break;
            }
            let pe = at - 1; // the '\n' ending the previous line
            let ps = memchr::memrchr(b'\n', &bytes[..pe]).map_or(0, |i| i + 1);
            before.push(cut_context(&text[ps..pe]));
            at = ps;
        }
        before.reverse();
        let mut after = Vec::new();
        let mut at = le;
        for _ in 0..context {
            if at >= text.len() {
                break;
            }
            let ns = at + 1;
            let ne = memchr::memchr(b'\n', &bytes[ns..]).map_or(text.len(), |i| ns + i);
            if ns >= text.len() {
                break;
            }
            after.push(cut_context(&text[ns..ne]));
            at = ne;
        }

        hits.push(Hit {
            line: line_no,
            col: utf16_len(&text[ls..start]),
            len: utf16_len(&text[start..end.min(le)]),
            text: cut,
            mark,
            cut: line.chars().count() > LINE_CHARS,
            before,
            after,
        });
    }
    (hits, total)
}

/// The hits in a large log, read line by line from disk: from its last
/// `tail` bytes, or all of it. Line numbers count from where reading began.
fn hits_in_log(
    path: &str,
    tail: Option<u64>,
    matchers: &[Regex],
    logs: &LogFilter,
    context: usize,
    keep: usize,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<(Vec<Hit>, usize)> {
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    let mut skip_partial = false;
    if let Some(t) = tail.filter(|&t| size > t) {
        f.seek(SeekFrom::Start(size - t))?;
        skip_partial = true; // started mid-line
    }
    let mut r = BufReader::with_capacity(256 * 1024, f);
    let mut buf = Vec::new();
    if skip_partial {
        r.read_until(b'\n', &mut buf)?;
        buf.clear();
    }
    let mut hits: Vec<Hit> = Vec::new();
    let mut total = 0usize;
    let mut recent: VecDeque<String> = VecDeque::with_capacity(context + 1);
    // Hits still collecting lines after them: (index in `hits`, lines still wanted).
    let mut waiting: Vec<(usize, usize)> = Vec::new();
    let mut line_no = 0u32;
    let mut entries = log_filter::Entries::default();
    loop {
        buf.clear();
        if r.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        line_no += 1;
        if line_no % 4096 == 0 && cancelled() {
            break;
        }
        let text = String::from_utf8_lossy(&buf);
        let line = text.trim_end_matches(['\n', '\r']);
        if !waiting.is_empty() {
            let ctx = cut_context(line);
            for (i, left) in waiting.iter_mut() {
                hits[*i].after.push(ctx.clone());
                *left -= 1;
            }
            waiting.retain(|(_, left)| *left > 0);
        }
        // Every line goes through the entries (a continuation line takes its
        // entry's level and time), kept or not.
        let kept = !logs.is_active() || entries.next_line(line, logs);
        let ranges = if kept { hit_ranges(line, matchers) } else { Vec::new() };
        if !ranges.is_empty() {
            total += ranges.len();
            for (s, e) in ranges {
                if hits.len() >= keep {
                    break;
                }
                let (cut, mark) = cut_around(line, s, e);
                hits.push(Hit {
                    line: line_no,
                    col: utf16_len(&line[..s]),
                    len: utf16_len(&line[s..e]),
                    text: cut,
                    mark,
                    cut: line.chars().count() > LINE_CHARS,
                    before: recent.iter().cloned().collect(),
                    after: Vec::new(),
                });
                if context > 0 {
                    waiting.push((hits.len() - 1, context));
                }
            }
        }
        if context > 0 {
            if recent.len() == context {
                recent.pop_front();
            }
            recent.push_back(cut_context(line));
        }
    }
    Ok((hits, total))
}

// ---------------------------------------------------------------------------
// Running a search
// ---------------------------------------------------------------------------

/// Hands found files to the caller as they come (in batches, by the caller's choice).
pub trait Sink {
    fn file(&mut self, f: FileHits);
    /// How far a long search has got (called now and then).
    fn progress(&mut self, _stats: &FindStats) {}
}

impl<F: FnMut(FileHits)> Sink for F {
    fn file(&mut self, f: FileHits) {
        self(f)
    }
}

/// Keeps the overall hit budget.
struct Budget {
    left: usize,
    truncated: bool,
}

impl Budget {
    fn keep(&self) -> usize {
        self.left.min(PER_FILE_HITS)
    }
    fn spend(&mut self, kept: usize, total: usize) {
        self.left -= kept.min(self.left);
        if kept < total {
            self.truncated = true;
        }
    }
}

fn matchers_for(req: &FindRequest) -> Result<Vec<Regex>> {
    let matchers = query_matchers(&req.query, &req.options)?;
    if matchers.is_empty() {
        return Err(anyhow!("Nothing to find"));
    }
    Ok(matchers)
}

/// Find in the indexed folders: the index's copy of each file, then large logs
/// from disk. Newest files first.
pub fn find_indexed(
    conn: &Connection,
    req: &FindRequest,
    roots: &[String],
    cfg: &IndexConfig,
    cancelled: &(dyn Fn() -> bool + Sync),
    sink: &mut dyn Sink,
) -> Result<FindStats> {
    let started = Instant::now();
    let matchers = matchers_for(req)?;
    let logs = req.log_filter().map_err(|e| anyhow!(e))?;
    let filter = req.filter(roots)?;
    let context = usize::from(req.context_lines.min(MAX_CONTEXT));
    let terms = if req.options.regex { Vec::new() } else { parse_terms(&req.query) };
    let mut stats = FindStats::default();
    let mut budget = Budget { left: MAX_HITS, truncated: false };

    let mut files = candidates(conn, &terms, &req.options)?;
    files.retain(|(_, path)| filter.allows(path));
    crate::text::for_each_chunk(
        conn,
        &files,
        |(id, _)| *id,
        |_, text| text,
        |(_, path), text| {
            if cancelled() {
                stats.cancelled = true;
                return false;
            }
            stats.files_searched += 1;
            let (hits, total) = match hits_in_doc(path, &text, &matchers, req.syntax, &logs, context, budget.keep()) {
                Ok(h) => h,
                Err(why) => {
                    stats.leave(why);
                    return true;
                }
            };
            if total == 0 {
                return true;
            }
            budget.spend(hits.len(), total);
            stats.files_matched += 1;
            stats.hits += total;
            sink.file(FileHits { path: path.clone(), source: FileSource::Index, hits, total, partial: None });
            true
        },
    )?;

    if !stats.cancelled {
        let tail = (!req.full_log_scan).then_some(cfg.stream_tail_bytes);
        for path in crate::search::large_files(conn, cfg)? {
            if cancelled() {
                stats.cancelled = true;
                break;
            }
            if !filter.allows(&path) {
                continue;
            }
            if !syntax_scope::streamable(&path, req.syntax) {
                stats.no_syntax += 1;
                continue;
            }
            if logs.is_active() && !log_filter::is_log(&path) {
                stats.not_logs += 1;
                continue;
            }
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let Ok((hits, total)) = hits_in_log(&path, tail, &matchers, &logs, context, budget.keep(), cancelled) else {
                continue;
            };
            stats.files_searched += 1;
            if total == 0 {
                continue;
            }
            budget.spend(hits.len(), total);
            stats.files_matched += 1;
            stats.hits += total;
            let partial = tail.filter(|&t| size > t).map(|t| {
                format!("Last {} MB only; line numbers count from there", t / (1024 * 1024))
            });
            sink.file(FileHits { path, source: FileSource::Log, hits, total, partial });
        }
    }

    stats.truncated = budget.truncated;
    stats.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(stats)
}

/// Find in documents given as text (the open buffers).
pub fn find_in_docs(
    docs: &[Doc],
    req: &FindRequest,
    roots: &[String],
    cancelled: &(dyn Fn() -> bool + Sync),
    sink: &mut dyn Sink,
) -> Result<FindStats> {
    let started = Instant::now();
    let matchers = matchers_for(req)?;
    let logs = req.log_filter().map_err(|e| anyhow!(e))?;
    let filter = req.filter(roots)?;
    let context = usize::from(req.context_lines.min(MAX_CONTEXT));
    let mut stats = FindStats::default();
    let mut budget = Budget { left: MAX_HITS, truncated: false };
    for d in docs {
        if cancelled() {
            stats.cancelled = true;
            break;
        }
        if !filter.allows(&d.path) {
            continue;
        }
        stats.files_searched += 1;
        let (hits, total) = match hits_in_doc(&d.path, &d.text, &matchers, req.syntax, &logs, context, budget.keep()) {
            Ok(h) => h,
            Err(why) => {
                stats.leave(why);
                continue;
            }
        };
        if total == 0 {
            continue;
        }
        budget.spend(hits.len(), total);
        stats.files_matched += 1;
        stats.hits += total;
        sink.file(FileHits { path: d.path.clone(), source: FileSource::Open, hits, total, partial: None });
    }
    stats.truncated = budget.truncated;
    stats.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(stats)
}

// ---------------------------------------------------------------------------
// A folder on disk
// ---------------------------------------------------------------------------

/// Files up to this size are read whole (and matched as one text, so a regex
/// may span lines); larger ones are read line by line, like a large log.
const READ_WHOLE: u64 = 16 * 1024 * 1024;
/// Files searched in parallel at a time: bounds memory as well as order.
const CHUNK: usize = 64;

/// Text from bytes: UTF-16 by its byte-order mark, else UTF-8 (lossily).
fn decode(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    let utf16 = |be: bool| {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) })
            .collect();
        std::borrow::Cow::Owned(String::from_utf16_lossy(&units))
    };
    match bytes {
        [0xFF, 0xFE, ..] => utf16(false),
        [0xFE, 0xFF, ..] => utf16(true),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest),
        _ => String::from_utf8_lossy(bytes),
    }
}

/// A NUL in the first 8 KB (and no UTF-16 mark): binary, not text.
fn looks_binary(head: &[u8]) -> bool {
    let utf16 = head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]);
    !utf16 && memchr::memchr(0, &head[..head.len().min(8192)]).is_some()
}

enum Scanned {
    Hits(Vec<Hit>, usize),
    Binary,
    Unreadable,
    /// Left out by the syntax scope or the log filter.
    Left(Leave),
}

fn scan_disk_file(
    path: &str,
    size: u64,
    matchers: &[Regex],
    scope: SyntaxScope,
    logs: &LogFilter,
    context: usize,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Scanned {
    if crate::database_file::is_left_alone(std::path::Path::new(path)) {
        return Scanned::Binary;
    }
    if size <= READ_WHOLE {
        let Ok(bytes) = std::fs::read(path) else { return Scanned::Unreadable };
        if looks_binary(&bytes) {
            return Scanned::Binary;
        }
        return match hits_in_doc(path, &decode(&bytes), matchers, scope, logs, context, PER_FILE_HITS) {
            Ok((hits, total)) => Scanned::Hits(hits, total),
            Err(why) => Scanned::Left(why),
        };
    }
    if !syntax_scope::streamable(path, scope) {
        return Scanned::Left(Leave::NoSyntax);
    }
    if logs.is_active() && !log_filter::is_log(path) {
        return Scanned::Left(Leave::NotLog);
    }
    let mut head = vec![0u8; 8192];
    let n = match std::fs::File::open(path).and_then(|mut f| std::io::Read::read(&mut f, &mut head)) {
        Ok(n) => n,
        Err(_) => return Scanned::Unreadable,
    };
    if looks_binary(&head[..n]) {
        return Scanned::Binary;
    }
    match hits_in_log(path, None, matchers, logs, context, PER_FILE_HITS, cancelled) {
        Ok((hits, total)) => Scanned::Hits(hits, total),
        Err(_) => Scanned::Unreadable,
    }
}

/// A folder's files as Find All walks them: `.gitignore` / `.ignore` and
/// hidden files left out unless the request asks for them, no symlinks
/// followed, siblings in name order.
pub fn folder_walker(root: &std::path::Path, req: &FindRequest) -> ignore::Walk {
    let use_ignore = !req.no_ignore;
    ignore::WalkBuilder::new(root)
        .hidden(!req.hidden)
        .ignore(use_ignore)
        .git_ignore(use_ignore)
        .git_global(use_ignore)
        .git_exclude(use_ignore)
        .parents(use_ignore)
        .require_git(false)
        .follow_links(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .build()
}

/// The largest file a folder search reads, from the request.
pub fn max_file_bytes(req: &FindRequest) -> u64 {
    u64::from(if req.max_file_mb == 0 { 500 } else { req.max_file_mb }) * 1024 * 1024
}

/// Find in a folder on disk, read directly: nothing is indexed or kept.
/// `.gitignore` / `.ignore` and hidden files are left out unless asked for;
/// binary files and files over the size limit are counted as skipped.
pub fn find_folder(
    root: &std::path::Path,
    req: &FindRequest,
    cancelled: &(dyn Fn() -> bool + Sync),
    sink: &mut dyn Sink,
) -> Result<FindStats> {
    use rayon::prelude::*;
    let started = Instant::now();
    let matchers = matchers_for(req)?;
    let logs = req.log_filter().map_err(|e| anyhow!(e))?;
    let root_s = root.to_string_lossy().into_owned();
    let filter = req.filter(std::slice::from_ref(&root_s))?;
    let context = usize::from(req.context_lines.min(MAX_CONTEXT));
    let max_bytes = max_file_bytes(req);
    let walker = folder_walker(root, req);

    let mut stats = FindStats::default();
    let mut budget = Budget { left: MAX_HITS, truncated: false };
    let mut chunk: Vec<(String, u64)> = Vec::with_capacity(CHUNK);

    let run_chunk = |chunk: &mut Vec<(String, u64)>, stats: &mut FindStats, budget: &mut Budget, sink: &mut dyn Sink| {
        let scanned: Vec<(String, u64, Scanned)> = chunk
            .par_drain(..)
            .map(|(path, size)| {
                let s = if cancelled() { Scanned::Unreadable } else { scan_disk_file(&path, size, &matchers, req.syntax, &logs, context, cancelled) };
                (path, size, s)
            })
            .collect();
        for (path, size, s) in scanned {
            match s {
                Scanned::Binary => stats.skipped += 1,
                Scanned::Unreadable => {}
                Scanned::Left(why) => stats.leave(why),
                Scanned::Hits(mut hits, total) => {
                    stats.files_searched += 1;
                    stats.bytes_read += size;
                    if total == 0 {
                        continue;
                    }
                    hits.truncate(budget.keep());
                    budget.spend(hits.len(), total);
                    stats.files_matched += 1;
                    stats.hits += total;
                    sink.file(FileHits { path, source: FileSource::Disk, hits, total, partial: None });
                }
            }
        }
        sink.progress(stats);
    };

    for entry in walker {
        if cancelled() {
            stats.cancelled = true;
            break;
        }
        let Ok(e) = entry else { continue };
        if !e.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = e.path().to_string_lossy().into_owned();
        if !filter.allows(&path) {
            continue;
        }
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        if size > max_bytes {
            stats.skipped += 1;
            continue;
        }
        chunk.push((path, size));
        if chunk.len() >= CHUNK {
            run_chunk(&mut chunk, &mut stats, &mut budget, sink);
        }
    }
    if !chunk.is_empty() && !stats.cancelled {
        run_chunk(&mut chunk, &mut stats, &mut budget, sink);
    }
    stats.truncated = budget.truncated;
    stats.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(stats)
}

// ---------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------

/// What a report says about the search behind it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportInfo {
    /// When it ran, as the user reads time ("2026-11-13 14:32").
    pub when: String,
    /// "Indexed folders", "Open files", …
    pub scope: String,
}

fn options_text(o: &SearchOptions) -> String {
    let mut parts = vec![if o.regex { "regex" } else { "terms" }];
    parts.push(if o.match_case { "match case" } else { "ignore case" });
    if o.whole_word {
        parts.push("whole word");
    }
    parts.join(" · ")
}

/// Inline code that survives backticks in the text.
fn md_code(s: &str) -> String {
    let fence = if s.contains('`') { "``" } else { "`" };
    let pad = if s.starts_with('`') || s.ends_with('`') { " " } else { "" };
    format!("{fence}{pad}{s}{pad}{fence}")
}

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A Markdown report: a summary table, then every kept hit as
/// `path:line:col  text` (⌘-click opens it), grouped by file.
pub fn report_markdown(req: &FindRequest, info: &ReportInfo, stats: &FindStats, files: &[FileHits], roots: &[String]) -> String {
    let filter = PathFilter { include: None, exclude: None, only: None, roots: {
        let mut r: Vec<String> = roots.iter().map(|r| r.trim_end_matches('/').to_string()).collect();
        r.sort_by_key(|r| std::cmp::Reverse(r.len()));
        r
    } };
    let mut out = String::new();
    out.push_str(&format!("# Find results: {}\n\n", md_code(&req.query)));
    out.push_str("| | |\n|---|---|\n");
    out.push_str(&format!("| Searched | {} |\n", md_cell(&info.when)));
    out.push_str(&format!("| Scope | {} |\n", md_cell(&info.scope)));
    out.push_str(&format!("| Options | {} |\n", options_text(&req.options)));
    if !req.labels.is_empty() {
        out.push_str(&format!("| Labels | {} |\n", md_cell(&req.labels.join(", "))));
    }
    let part = match req.syntax {
        SyntaxScope::Anywhere => None,
        SyntaxScope::Code => Some("Code only"),
        SyntaxScope::Comments => Some("Comments and text only"),
        SyntaxScope::Strings => Some("Strings only"),
    };
    if let Some(p) = part {
        out.push_str(&format!("| Where | {p} |\n"));
    }
    let mut logs = Vec::new();
    if req.log_level != Level::Any {
        logs.push(format!("{:?} and above", req.log_level).to_lowercase());
    }
    if !req.log_since.trim().is_empty() {
        logs.push(format!("from {}", req.log_since.trim()));
    }
    if !req.log_until.trim().is_empty() {
        logs.push(format!("until {}", req.log_until.trim()));
    }
    if !logs.is_empty() {
        out.push_str(&format!("| Logs | {} |\n", md_cell(&logs.join(" · "))));
    }
    if !req.include.trim().is_empty() {
        out.push_str(&format!("| Include | {} |\n", md_cell(&md_code(req.include.trim()))));
    }
    if !req.exclude.trim().is_empty() {
        out.push_str(&format!("| Exclude | {} |\n", md_cell(&md_code(req.exclude.trim()))));
    }
    out.push_str(&format!(
        "| Found | **{} in {}** · {} searched in {:.2} s |\n\n",
        plural(stats.hits, "match", "matches"),
        plural(stats.files_matched, "file", "files"),
        plural(stats.files_searched, "file", "files"),
        stats.elapsed_ms as f64 / 1000.0
    ));
    if stats.cancelled {
        out.push_str("> The search was stopped before it finished: these are the files found until then.\n\n");
    }
    if stats.truncated {
        out.push_str(&format!(
            "> Not every match is listed: at most {PER_FILE_HITS} per file and {MAX_HITS} in all. Narrow the search to see the rest.\n\n"
        ));
    }
    for f in files {
        out.push_str(&format!(
            "## {} — {}\n\n",
            filter.relative(&f.path),
            plural(f.total, "match", "matches")
        ));
        if let Some(p) = &f.partial {
            out.push_str(&format!("> {p}.\n\n"));
        }
        if f.hits.len() < f.total {
            out.push_str(&format!("> {} of {} listed.\n\n", f.hits.len(), f.total));
        }
        // A fence long enough not to be closed by the text inside it.
        let longest = f
            .hits
            .iter()
            .flat_map(|h| std::iter::once(&h.text).chain(&h.before).chain(&h.after))
            .map(|t| {
                let mut run = 0;
                let mut best = 0;
                for c in t.chars() {
                    run = if c == '`' { run + 1 } else { 0 };
                    best = best.max(run);
                }
                best
            })
            .max()
            .unwrap_or(0);
        let fence = "`".repeat((longest + 1).max(3));
        out.push_str(&format!("{fence}text\n"));
        // grep's layout: `path:line:col  text` for a hit, `path-line-  text`
        // for context, `--` between separate stretches. A line is written
        // once: a hit line is never repeated as another hit's context.
        let hit_lines: std::collections::HashSet<u32> = f.hits.iter().map(|h| h.line).collect();
        let mut printed = 0u32;
        for h in &f.hits {
            let first_ctx = h.line.saturating_sub(h.before.len() as u32).max(1);
            if printed > 0 && first_ctx > printed + 1 {
                out.push_str("--\n");
            }
            for (i, b) in h.before.iter().enumerate() {
                let n = h.line - h.before.len() as u32 + i as u32;
                if n > printed && !hit_lines.contains(&n) {
                    out.push_str(&format!("{}-{}-  {}\n", f.path, n, b));
                    printed = n;
                }
            }
            out.push_str(&format!("{}:{}:{}  {}\n", f.path, h.line, h.col + 1, h.text));
            printed = printed.max(h.line);
            for (i, a) in h.after.iter().enumerate() {
                let n = h.line + 1 + i as u32;
                if n > printed && !hit_lines.contains(&n) {
                    out.push_str(&format!("{}-{}-  {}\n", f.path, n, a));
                    printed = n;
                }
            }
        }
        out.push_str(&format!("{fence}\n\n"));
    }
    out
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// One row per kept hit: path, line, column (from 1), text.
pub fn report_csv(files: &[FileHits]) -> String {
    let mut out = String::from("path,line,column,text\n");
    for f in files {
        for h in &f.hits {
            out.push_str(&format!("{},{},{},{}\n", csv_field(&f.path), h.line, h.col + 1, csv_field(&h.text)));
        }
    }
    out
}

/// The whole result, for scripts.
pub fn report_json(req: &FindRequest, info: &ReportInfo, stats: &FindStats, files: &[FileHits]) -> String {
    let v = serde_json::json!({
        "query": req.query,
        "labels": req.labels,
        "options": req.options,
        "include": req.include,
        "exclude": req.exclude,
        "contextLines": req.context_lines,
        "scope": info.scope,
        "searched": info.when,
        "stats": stats,
        "files": files,
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(q: &str) -> Vec<Regex> {
        query_matchers(q, &SearchOptions::default()).unwrap()
    }

    #[test]
    fn every_hit_with_line_column_and_context() {
        let text = "alpha\nbeta timeout_ms: 30\ngamma\ndelta timeout_ms: 5 timeout_ms: 6\nend";
        let (hits, total) = hits_in_text(text, &m("timeout_ms"), 1, 100);
        assert_eq!(total, 3);
        assert_eq!((hits[0].line, hits[0].col, hits[0].len), (2, 5, 10));
        assert_eq!(hits[0].before, vec!["alpha"]);
        assert_eq!(hits[0].after, vec!["gamma"]);
        assert_eq!((hits[1].line, hits[1].col), (4, 6));
        assert_eq!((hits[2].line, hits[2].col), (4, 20));
        assert_eq!(hits[2].after, vec!["end"]);
        assert_eq!(hits[2].mark, [20, 30]);
    }

    #[test]
    fn every_term_must_occur() {
        assert_eq!(hits_in_text("one two", &m("one three"), 0, 10).1, 0);
        let (hits, total) = hits_in_text("one two one", &m("one two"), 0, 10);
        assert_eq!(total, 3);
        assert_eq!(hits.len(), 3);
    }

    #[test]
    fn columns_are_utf16() {
        let (hits, _) = hits_in_text("🙂 é find", &m("find"), 0, 10);
        assert_eq!(hits[0].col, 5); // 🙂 is two UTF-16 units
        assert_eq!(hits[0].mark, [5, 9]);
    }

    #[test]
    fn keeps_at_most_what_it_is_asked_to() {
        let text = "x\n".repeat(50);
        let (hits, total) = hits_in_text(&text, &m("x"), 0, 7);
        assert_eq!((hits.len(), total), (7, 50));
    }

    #[test]
    fn long_lines_are_cut_around_the_hit() {
        let line = format!("{}needle{}", "a".repeat(1000), "b".repeat(1000));
        let (hits, _) = hits_in_text(&line, &m("needle"), 0, 1);
        let h = &hits[0];
        assert!(h.text.starts_with('…') && h.text.ends_with('…'));
        let units: Vec<u16> = h.text.encode_utf16().collect();
        assert_eq!(String::from_utf16(&units[h.mark[0] as usize..h.mark[1] as usize]).unwrap(), "needle");
        assert_eq!(h.col, 1000);
    }

    #[test]
    fn patterns_by_name_and_by_folder() {
        let roots = vec!["/w/infra".to_string()];
        let f = PathFilter::new("deploy/**, *.yml", "archive", &roots).unwrap();
        assert!(f.allows("/w/infra/deploy/api.json"));
        assert!(f.allows("/w/infra/services/gw/config.yml"));
        assert!(!f.allows("/w/infra/services/gw/config.toml"));
        assert!(!f.allows("/w/infra/deploy/archive/old.yml"));
        let all = PathFilter::new("", "", &roots).unwrap();
        assert!(all.allows("/anywhere/x.txt"));
        assert!(PathFilter::new("[", "", &roots).is_err());
    }

    #[test]
    fn a_log_is_read_line_by_line() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("app.log");
        std::fs::write(&p, "a ok\nb ERROR x\nc ok\nd ERROR y\ne ok\n").unwrap();
        let path = p.to_string_lossy().into_owned();
        let (hits, total) = hits_in_log(&path, None, &m("ERROR"), &LogFilter::default(), 1, 10, &|| false).unwrap();
        assert_eq!(total, 2);
        assert_eq!((hits[0].line, hits[0].col), (2, 2));
        assert_eq!(hits[0].before, vec!["a ok"]);
        assert_eq!(hits[0].after, vec!["c ok"]);
        assert_eq!(hits[1].after, vec!["e ok"]);
        // From the tail: the partial first line is skipped, lines count from there.
        let (hits, _) = hits_in_log(&path, Some(16), &m("ERROR"), &LogFilter::default(), 0, 10, &|| false).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "d ERROR y");
    }

    #[test]
    fn a_folder_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "one needle here\nnone\n").unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/b.yml"), "needle: 1\n").unwrap();
        std::fs::write(root.join("bin.dat"), b"needle\0\x01\x02").unwrap();
        // UTF-16 LE with its mark.
        let mut u16 = vec![0xFF, 0xFE];
        for u in "x needle".encode_utf16() {
            u16.extend_from_slice(&u.to_le_bytes());
        }
        std::fs::write(root.join("wide.txt"), u16).unwrap();
        std::fs::write(root.join(".hidden.txt"), "needle").unwrap();
        std::fs::write(root.join("ignored.log"), "needle").unwrap();
        std::fs::write(root.join(".gitignore"), "*.log\n").unwrap();

        let req = FindRequest { query: "needle".into(), ..Default::default() };
        let mut found: Vec<FileHits> = Vec::new();
        let stats = find_folder(root, &req, &|| false, &mut |f: FileHits| found.push(f)).unwrap();
        let names: Vec<String> = found.iter().map(|f| f.path.rsplit('/').next().unwrap().to_string()).collect();
        assert_eq!(names, vec!["a.txt", "b.yml", "wide.txt"]);
        assert_eq!(stats.skipped, 1); // bin.dat
        assert_eq!(found[2].hits[0].col, 2);
        assert!(found.iter().all(|f| f.source == FileSource::Disk));

        // Hidden and ignored files when asked for; include patterns relative to the folder.
        let req = FindRequest { query: "needle".into(), hidden: true, no_ignore: true, include: "*.log, .hidden.txt".into(), ..Default::default() };
        let mut found: Vec<FileHits> = Vec::new();
        find_folder(root, &req, &|| false, &mut |f: FileHits| found.push(f)).unwrap();
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn a_syntax_scope_keeps_hits_to_comments_and_leaves_out_unknown_files() {
        let docs = vec![
            Doc { path: "/w/a.rs".into(), text: "// key\nlet key = 1;\n".into() },
            Doc { path: "/w/c.yaml".into(), text: "key: 1\n".into() },
        ];
        let req = FindRequest { query: "key".into(), syntax: SyntaxScope::Comments, ..Default::default() };
        let mut found: Vec<FileHits> = Vec::new();
        let stats = find_in_docs(&docs, &req, &[], &|| false, &mut |f: FileHits| found.push(f)).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].total, found[0].hits[0].line), (1, 1));
        assert_eq!(stats.no_syntax, 1);
    }

    #[test]
    fn a_log_filter_keeps_error_lines_and_leaves_out_other_files() {
        let docs = vec![
            Doc { path: "/w/app.log".into(), text: "2026-11-12 10:00 INFO db up\n2026-11-12 10:01 ERROR db down\n".into() },
            Doc { path: "/w/notes.md".into(), text: "db notes\n".into() },
        ];
        let req = FindRequest { query: "db".into(), log_level: Level::Error, ..Default::default() };
        let mut found: Vec<FileHits> = Vec::new();
        let stats = find_in_docs(&docs, &req, &[], &|| false, &mut |f: FileHits| found.push(f)).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].total, found[0].hits[0].line), (1, 2));
        assert_eq!(stats.not_logs, 1);
        let bad = FindRequest { query: "db".into(), log_since: "soon".into(), ..Default::default() };
        assert!(find_in_docs(&docs, &bad, &[], &|| false, &mut |_: FileHits| {}).is_err());
    }

    #[test]
    fn reports() {
        let req = FindRequest { query: "timeout_ms".into(), include: "*.yml".into(), ..Default::default() };
        let info = ReportInfo { when: "2026-11-13 14:32".into(), scope: "Indexed folders".into() };
        let (hits, total) = hits_in_text("a\ntimeout_ms: 3\nb", &m("timeout_ms"), 1, 10);
        let files = vec![FileHits { path: "/w/infra/api.yml".into(), source: FileSource::Index, hits, total, partial: None }];
        let stats = FindStats { files_searched: 4, files_matched: 1, hits: 1, ..Default::default() };
        let md = report_markdown(&req, &info, &stats, &files, &["/w/infra".to_string()]);
        assert!(md.starts_with("# Find results: `timeout_ms`\n"));
        assert!(md.contains("| Include | `*.yml` |"));
        assert!(md.contains("**1 match in 1 file** · 4 files searched"));
        assert!(md.contains("## api.yml — 1 match"));
        assert!(md.contains("/w/infra/api.yml-1-  a\n/w/infra/api.yml:2:1  timeout_ms: 3\n/w/infra/api.yml-3-  b\n"));
        let csv = report_csv(&files);
        assert_eq!(csv, "path,line,column,text\n/w/infra/api.yml,2,1,timeout_ms: 3\n");
        let json: serde_json::Value = serde_json::from_str(&report_json(&req, &info, &stats, &files)).unwrap();
        assert_eq!(json["files"][0]["hits"][0]["line"], 2);
    }
}
