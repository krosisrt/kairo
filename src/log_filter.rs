//! Log filters for Find All: only lines at or above a level, and/or within a
//! time range.
//!
//! A log line's level is its first level word (`ERROR`, `warn`, `[info]`,
//! `level=debug` …) near its start, and its time the first `YYYY-MM-DD HH:MM`
//! (with `T` or a space, seconds optional) in it. A line with neither — the
//! rest of a stack trace, a wrapped message — belongs to the entry above it
//! and takes its level and time.
//!
//! With a filter set, only logs are searched: `.log` files, rotated ones
//! (`app.log.1`) and `.out`.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Levels, least severe first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    #[default]
    Any,
    Debug,
    Info,
    Warn,
    Error,
}

fn level_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(trace|debug|dbg|info|notice|warn|warning|error|err|severe|fatal|critical|crit|panic|emerg|alert)\b")
            .expect("level pattern")
    })
}

fn time_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2})(?::(\d{2}))?").expect("time pattern")
    })
}

/// A level word's rank: 0 trace, 1 debug, 2 info, 3 warn, 4 error and worse.
fn rank(word: &str) -> u8 {
    match word.to_ascii_lowercase().as_str() {
        "trace" => 0,
        "debug" | "dbg" => 1,
        "info" | "notice" => 2,
        "warn" | "warning" => 3,
        _ => 4,
    }
}

fn level_floor(l: Level) -> u8 {
    match l {
        Level::Any => 0,
        Level::Debug => 1,
        Level::Info => 2,
        Level::Warn => 3,
        Level::Error => 4,
    }
}

/// A time as a sortable number: YYYYMMDDHHMMSS.
pub fn parse_time(s: &str) -> Option<u64> {
    let c = time_re().captures(s)?;
    let n = |i: usize| c.get(i).map_or(0, |m| m.as_str().parse::<u64>().unwrap_or(0));
    Some(((((n(1) * 100 + n(2)) * 100 + n(3)) * 100 + n(4)) * 100 + n(5)) * 100 + n(6))
}

/// How far into a line its level word may be (a prefix of time, host, pid…).
const LEVEL_WITHIN: usize = 96;

/// What a line says about its entry: its level rank and time, where it has them.
fn line_info(line: &str) -> (Option<u8>, Option<u64>) {
    let head = match line.char_indices().nth(LEVEL_WITHIN) {
        Some((i, _)) => &line[..i],
        None => line,
    };
    let level = level_re().find(head).map(|m| rank(m.as_str()));
    let time = parse_time(head);
    (level, time)
}

/// A filter, from the request's fields.
#[derive(Debug, Clone, Default)]
pub struct LogFilter {
    min: u8,
    since: Option<u64>,
    until: Option<u64>,
}

impl LogFilter {
    /// `since` / `until` as typed ("2026-11-13 14:32", "2026-11-13T14:32"); empty = open.
    /// A `until` without seconds takes the whole minute.
    pub fn new(level: Level, since: &str, until: &str) -> Result<Self, String> {
        let bound = |s: &str, end: bool| -> Result<Option<u64>, String> {
            let s = s.trim();
            if s.is_empty() {
                return Ok(None);
            }
            // A date alone means its start (or, for "until", its end).
            let full = if s.len() == 10 { format!("{s} {}", if end { "23:59:59" } else { "00:00" }) } else { s.to_string() };
            let t = parse_time(&full).ok_or_else(|| format!("Not a date and time: “{s}” (like 2026-11-13 14:32)"))?;
            let seconds_given = time_re().captures(&full).and_then(|c| c.get(6)).is_some();
            Ok(Some(if end && !seconds_given { t + 59 } else { t }))
        };
        Ok(LogFilter { min: level_floor(level), since: bound(since, false)?, until: bound(until, true)? })
    }

    pub fn is_active(&self) -> bool {
        self.min > 0 || self.since.is_some() || self.until.is_some()
    }

    fn keeps(&self, level: Option<u8>, time: Option<u64>) -> bool {
        if self.min > 0 && level.is_none_or(|l| l < self.min) {
            return false;
        }
        if self.since.is_some() || self.until.is_some() {
            let Some(t) = time else { return false };
            if self.since.is_some_and(|s| t < s) || self.until.is_some_and(|u| t > u) {
                return false;
            }
        }
        true
    }
}

/// Whether `path` is a log (what the filters apply to).
pub fn is_log(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_ascii_lowercase();
    name.ends_with(".log") || name.ends_with(".out") || name.contains(".log.")
}

/// Follows a log line by line: the entry each line belongs to.
#[derive(Default)]
pub struct Entries {
    level: Option<u8>,
    time: Option<u64>,
}

impl Entries {
    /// Take the next line; whether the filter keeps it.
    pub fn next_line(&mut self, line: &str, f: &LogFilter) -> bool {
        let (level, time) = line_info(line);
        // A line with a time or a level starts an entry; others continue one.
        if level.is_some() || time.is_some() {
            self.level = level;
            self.time = time.or(self.time);
        }
        f.keeps(self.level, self.time)
    }
}

/// `ranges` (hits in `text`) kept to the lines the filter keeps.
pub fn filter_ranges(text: &str, ranges: Vec<(usize, usize)>, f: &LogFilter) -> Vec<(usize, usize)> {
    if ranges.is_empty() {
        return ranges;
    }
    let mut out = Vec::with_capacity(ranges.len());
    let mut entries = Entries::default();
    let mut it = ranges.into_iter().peekable();
    let mut pos = 0;
    let bytes = text.as_bytes();
    while pos <= text.len() {
        let end = memchr::memchr(b'\n', &bytes[pos..]).map_or(text.len(), |i| pos + i);
        let keep = entries.next_line(text[pos..end].trim_end_matches('\r'), f);
        while let Some(&(s, e)) = it.peek() {
            if s > end {
                break;
            }
            if keep {
                out.push((s, e));
            }
            it.next();
        }
        if it.peek().is_none() || end >= text.len() {
            break;
        }
        pos = end + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "2026-11-12 02:14:07 INFO started\n\
                       2026-11-12 02:14:08 ERROR connection reset\n\
                       \tat pool.acquire(pool.rs:12) connection\n\
                       2026-11-12 03:00:00 WARN slow connection\n\
                       2026-11-13 09:00:00 error connection lost\n";

    fn kept(f: &LogFilter) -> Vec<usize> {
        let ranges: Vec<(usize, usize)> = LOG.match_indices("connection").map(|(i, m)| (i, i + m.len())).collect();
        let lines: Vec<usize> = filter_ranges(LOG, ranges, f)
            .into_iter()
            .map(|(s, _)| LOG[..s].matches('\n').count() + 1)
            .collect();
        lines
    }

    #[test]
    fn by_level_with_continuation_lines() {
        let f = LogFilter::new(Level::Error, "", "").unwrap();
        assert_eq!(kept(&f), vec![2, 3, 5]);
        let f = LogFilter::new(Level::Warn, "", "").unwrap();
        assert_eq!(kept(&f), vec![2, 3, 4, 5]);
    }

    #[test]
    fn by_time() {
        let f = LogFilter::new(Level::Any, "2026-11-12 02:30", "2026-11-12").unwrap();
        assert_eq!(kept(&f), vec![4]);
        let f = LogFilter::new(Level::Any, "", "2026-11-12T02:14").unwrap();
        assert_eq!(kept(&f), vec![2, 3]);
        assert!(LogFilter::new(Level::Any, "yesterday", "").is_err());
        assert!(!LogFilter::new(Level::Any, " ", "").unwrap().is_active());
    }

    #[test]
    fn what_counts_as_a_log() {
        assert!(is_log("/v/app.log") && is_log("/v/app.log.3") && is_log("/v/run.out"));
        assert!(!is_log("/v/notes.md") && !is_log("/v/logger.rs"));
    }
}
