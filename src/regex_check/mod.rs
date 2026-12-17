//! The Regex Checker: one pattern, run by the real engine of each flavour.
//!
//! Built-in engines are compiled into the app or come with the system: Rust
//! `regex`, PCRE2, PostgreSQL's engine (compiled from its C sources), the
//! system's POSIX `regcomp` (also Linux's GNU flavour: exactly on Linux,
//! closely on macOS through its "enhanced" mode) and, on macOS, ICU from
//! libicucore, and Python's `re` (CPython's pattern compiler ported to Rust,
//! on a Rust port of its matcher). Java and .NET run as small native helpers
//! shipped with the app (built at build time), Perl as the system's own; each
//! gets a driver script or program on stdin. JavaScript itself runs in the webview.
//!
//! Every engine reports match positions in its own unit (UTF-8 bytes, code
//! points, UTF-16 units). Results leave here in UTF-16 units, the editor's.

mod builtin;
mod external;
mod icu;
mod postgres;
mod python;
pub(crate) mod offsets;
mod template;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub use external::{detect, Detected};

/// Every flavour the checker knows. JavaScript runs in the webview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Engine {
    Rust,
    /// Go's RE2 syntax, checked with the Rust engine (the same design).
    Go,
    Pcre2,
    /// This system's grep -E / sed -E (BSD on macOS, GNU on Linux).
    PosixEre,
    /// This system's grep / sed.
    PosixBre,
    /// Linux's GNU grep -E / sed -E: exact on Linux, close on macOS.
    GnuEre,
    /// Linux's GNU grep / sed.
    GnuBre,
    /// PostgreSQL's ~, regexp_matches, regexp_replace (its own engine, compiled in).
    Postgres,
    Perl,
    Python,
    Java,
    Dotnet,
    Icu,
}

impl Engine {
    pub fn is_external(self) -> bool {
        matches!(self, Engine::Perl | Engine::Java | Engine::Dotnet)
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Flags {
    /// Ignore case.
    #[serde(default)]
    pub i: bool,
    /// `^` and `$` at each line.
    #[serde(default)]
    pub m: bool,
    /// `.` matches a newline too.
    #[serde(default)]
    pub s: bool,
    /// Spaces and `#` comments in the pattern are ignored.
    #[serde(default)]
    pub x: bool,
    /// The flavour's Unicode mode, where it has one (PCRE2's UCP).
    #[serde(default)]
    pub u: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckRequest {
    pub pattern: String,
    #[serde(default)]
    pub flags: Flags,
    pub text: String,
    /// The replacement, already written in each engine's own syntax.
    #[serde(default)]
    pub replace: HashMap<Engine, String>,
    pub engines: Vec<Engine>,
    /// Per engine, for the built-in ones (default 250 ms).
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// Per engine, for installed languages, start-up included (default 4 s).
    #[serde(default)]
    pub process_timeout_ms: Option<u64>,
    /// Paths chosen in Settings, overriding detection.
    #[serde(default)]
    pub paths: HashMap<Engine, String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Span {
    /// UTF-16 units from the start of the text.
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Group {
    pub index: usize,
    pub name: Option<String>,
    /// None when the group took no part in the match.
    pub span: Option<Span>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Match {
    pub span: Span,
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Outcome {
    Matched,
    /// The engine refused the pattern. `at` is a character offset in the pattern, when known.
    Rejected { message: String, at: Option<usize> },
    /// Ran out of time, or hit the engine's own backtracking limit.
    Stopped { after_ms: u64, reason: String },
    NotInstalled { hint: String },
    Failed { message: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineResult {
    pub engine: Engine,
    pub version: String,
    pub outcome: Outcome,
    pub matches: Vec<Match>,
    /// Matches found, which may be more than are listed.
    pub total: usize,
    /// More matches than `total` (counting stopped).
    pub more: bool,
    pub replaced: Option<String>,
    pub elapsed_us: u64,
}

/// Matches listed per engine; more are counted, up to `MAX_COUNT`.
pub const MAX_LISTED: usize = 1000;
pub const MAX_COUNT: usize = 100_000;
/// Longer texts are cut (and the result says so).
pub const MAX_TEXT: usize = 2 * 1024 * 1024;

impl EngineResult {
    fn new(engine: Engine, version: impl Into<String>, outcome: Outcome) -> Self {
        EngineResult {
            engine,
            version: version.into(),
            outcome,
            matches: Vec::new(),
            total: 0,
            more: false,
            replaced: None,
            elapsed_us: 0,
        }
    }
}

/// What an engine produced, in its own units, before conversion.
#[derive(Debug, Default)]
pub(crate) struct Raw {
    pub version: String,
    /// (start, end) of the match, then each group's span by index.
    pub matches: Vec<RawMatch>,
    pub total: usize,
    pub more: bool,
    pub replaced: Option<String>,
    pub names: Vec<Option<String>>,
}

#[derive(Debug, Clone)]
pub(crate) struct RawMatch {
    pub start: usize,
    pub end: usize,
    pub groups: Vec<Option<(usize, usize)>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    Bytes,
    CodePoints,
    Utf16,
}

pub(crate) enum RawOutcome {
    Ok(Raw, Unit),
    Rejected { version: String, message: String, at: Option<usize> },
    Stopped { version: String, reason: String },
    NotInstalled { hint: String },
    Failed { version: String, message: String },
}

/// Cut the text to `MAX_TEXT` on a character boundary.
pub fn clip(text: &str) -> &str {
    if text.len() <= MAX_TEXT {
        return text;
    }
    let mut end = MAX_TEXT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn finish(engine: Engine, raw: RawOutcome, text: &str, conv: &offsets::Converter, elapsed: Duration) -> EngineResult {
    let elapsed_us = elapsed.as_micros() as u64;
    let mut r = match raw {
        RawOutcome::Ok(raw, unit) => {
            let to16 = |p: usize| conv.to_utf16(text, p, unit);
            let matches = raw
                .matches
                .iter()
                .map(|m| Match {
                    span: Span { start: to16(m.start), end: to16(m.end) },
                    groups: m
                        .groups
                        .iter()
                        .enumerate()
                        .map(|(i, g)| Group {
                            index: i + 1,
                            name: raw.names.get(i + 1).cloned().flatten(),
                            span: g.map(|(s, e)| Span { start: to16(s), end: to16(e) }),
                        })
                        .collect(),
                })
                .collect();
            EngineResult {
                engine,
                version: raw.version,
                outcome: Outcome::Matched,
                matches,
                total: raw.total,
                more: raw.more,
                replaced: raw.replaced,
                elapsed_us,
            }
        }
        RawOutcome::Rejected { version, message, at } => EngineResult::new(engine, version, Outcome::Rejected { message, at }),
        RawOutcome::Stopped { version, reason } => {
            EngineResult::new(engine, version, Outcome::Stopped { after_ms: elapsed.as_millis() as u64, reason })
        }
        RawOutcome::NotInstalled { hint } => EngineResult::new(engine, "", Outcome::NotInstalled { hint }),
        RawOutcome::Failed { version, message } => EngineResult::new(engine, version, Outcome::Failed { message }),
    };
    r.elapsed_us = elapsed_us;
    r
}

/// Run every engine asked for, each on its own thread, and wait for each
/// until its time is up. A built-in engine that is still running then is
/// reported as stopped (its thread is left to finish; the engines' own
/// backtracking limits make sure it does). An installed language's process
/// is killed.
pub fn check(req: &CheckRequest) -> Vec<EngineResult> {
    let text: std::sync::Arc<str> = clip(&req.text).into();
    let conv = std::sync::Arc::new(offsets::Converter::default());
    let timeout = Duration::from_millis(req.timeout_ms.unwrap_or(250).clamp(10, 10_000));
    let process_timeout = Duration::from_millis(req.process_timeout_ms.unwrap_or(4000).clamp(100, 30_000));

    let mut pending = Vec::new();
    for &engine in &req.engines {
        let (tx, rx) = mpsc::channel();
        let pattern = req.pattern.clone();
        let flags = req.flags;
        let text = text.clone();
        let replace = req.replace.get(&engine).cloned();
        let path = req.paths.get(&engine).cloned();
        let started = Instant::now();
        std::thread::spawn(move || {
            let raw = if engine.is_external() {
                external::run(engine, &pattern, flags, &text, replace.as_deref(), path.as_deref(), process_timeout)
            } else {
                builtin::run(engine, &pattern, flags, &text, replace.as_deref(), timeout)
            };
            let _ = tx.send(raw);
        });
        let wait = if engine.is_external() { process_timeout + Duration::from_millis(500) } else { timeout };
        pending.push((engine, rx, started, wait));
    }

    pending
        .into_iter()
        .map(|(engine, rx, started, wait)| {
            let left = wait.saturating_sub(started.elapsed());
            match rx.recv_timeout(left) {
                Ok(raw) => finish(engine, raw, &text, &conv, started.elapsed()),
                Err(_) => {
                    let version = builtin::version(engine);
                    finish(
                        engine,
                        RawOutcome::Stopped { version, reason: format!("still running after {} ms", wait.as_millis()) },
                        &text,
                        &conv,
                        started.elapsed(),
                    )
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
