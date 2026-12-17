//! Python's `re`, built in: CPython 3.13's pattern compiler (Lib/re/_parser.py,
//! _compiler.py, _constants.py, _casefix.py) ported to Rust, running on CPython's
//! _sre matcher as ported to Rust by RustPython (`sre/`, vendored from
//! `rustpython-sre_engine` 0.6.0 and fixed where it differed from CPython).
//! Errors carry CPython's messages and positions; matching is re.finditer's,
//! replacing re.sub's with a str template.

mod casefix;
mod compiler;
mod constants;
mod parser;
mod sre;
mod template;
mod unicode;

use super::{Flags, Raw, RawMatch, RawOutcome, Unit, MAX_COUNT, MAX_LISTED};
use constants::{SRE_FLAG_DOTALL, SRE_FLAG_IGNORECASE, SRE_FLAG_MULTILINE, SRE_FLAG_VERBOSE};
use sre::{Request, SearchIter, State};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub(crate) const VERSION: &str = "Python 3.13 re (built in)";

/// Set while a search runs. The matcher can't be interrupted, so a runaway
/// search goes on after the checker stops waiting; the next check says so
/// instead of starting a second one.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Tests that touch RUNNING (through `check`) take this, so they don't see each other.
#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A compiled pattern: the matcher's code, its group count and names.
pub(crate) struct Compiled {
    pub code: Vec<u32>,
    /// Capturing groups, group 0 not counted.
    pub groups: usize,
    /// Index i: group i's name.
    pub names: Vec<Option<String>>,
    pub groupindex: Vec<(String, usize)>,
}

/// re.compile(pattern, flags), as CPython 3.13 does it.
pub(crate) fn compile(pattern: &str, flags: Flags) -> Result<Compiled, parser::Error> {
    let mut f = 0;
    if flags.i {
        f |= SRE_FLAG_IGNORECASE;
    }
    if flags.m {
        f |= SRE_FLAG_MULTILINE;
    }
    if flags.s {
        f |= SRE_FLAG_DOTALL;
    }
    if flags.x {
        f |= SRE_FLAG_VERBOSE;
    }
    // `u` is a str pattern's default (UNICODE) in Python.
    let chars: Vec<char> = pattern.chars().collect();
    let p = parser::parse_pattern(&chars, f)?;
    let code = compiler::compile(&p, f)?;
    let groups = p.state.groups() - 1;
    let mut names = vec![None; groups + 1];
    for (n, i) in &p.state.groupdict {
        names[*i] = Some(n.clone());
    }
    Ok(Compiled { code, groups, names, groupindex: p.state.groupdict.clone() })
}

/// Parse and compile on a thread with a large stack: the parser recurses
/// once per nesting level, up to CPython's own recursion limit.
fn compile_big_stack(pattern: &str, flags: Flags) -> Result<Result<Compiled, parser::Error>, String> {
    std::thread::scope(|s| {
        let spawned = std::thread::Builder::new()
            .name("python-re-compile".into())
            .stack_size(64 << 20)
            .spawn_scoped(s, || compile(pattern, flags));
        match spawned {
            Ok(h) => h.join().map_err(|_| "the pattern compiler failed (internal error)".to_string()),
            Err(e) => Err(format!("could not start the pattern compiler: {e}")),
        }
    })
}

pub(crate) fn run(pattern: &str, flags: Flags, text: &str, replace: Option<&str>, seconds: f64) -> RawOutcome {
    if RUNNING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return RawOutcome::Stopped { version: VERSION.into(), reason: "the previous Python check is still running".into() };
    }
    struct Release;
    impl Drop for Release {
        fn drop(&mut self) {
            RUNNING.store(false, Ordering::Release);
        }
    }
    let _release = Release;
    run_unguarded(pattern, flags, text, replace, seconds)
}

/// `run` without the one-at-a-time guard (tests run many at once).
pub(crate) fn run_unguarded(pattern: &str, flags: Flags, text: &str, replace: Option<&str>, seconds: f64) -> RawOutcome {
    let version = VERSION.to_string();
    let c = match compile_big_stack(pattern, flags) {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => return RawOutcome::Rejected { version, message: e.text, at: e.pos },
        Err(message) => return RawOutcome::Failed { version, message },
    };
    // re.sub parses the template before it searches.
    let template = replace.map(|t| {
        let chars: Vec<char> = t.chars().collect();
        template::parse_template(&chars, c.groups, &c.groupindex)
    });
    let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| search(&c, text, template.as_ref(), seconds)));
    match found {
        Ok(Ok(mut raw)) => {
            if let Some(Err(e)) = &template {
                raw.replaced = Some(format!("(the replacement failed: {})", e.text));
            }
            raw.names = c.names;
            raw.version = version;
            RawOutcome::Ok(raw, Unit::CodePoints)
        }
        Ok(Err(reason)) => RawOutcome::Stopped { version, reason },
        Err(_) => RawOutcome::Failed { version, message: "the matcher failed (internal error)".into() },
    }
}

/// re.finditer over the whole text (and re.sub, when there is a template).
fn search(
    c: &Compiled,
    text: &str,
    template: Option<&Result<Vec<template::Piece>, parser::Error>>,
    seconds: f64,
) -> Result<Raw, String> {
    let chars: Vec<char> = text.chars().collect();
    let piece = |a: usize, b: usize| chars[a.min(b)..b].iter().collect::<String>();
    let pieces = match template {
        Some(Ok(p)) => Some(p),
        _ => None,
    };
    let mut out = pieces.map(|_| String::new());
    let mut last = 0usize;
    let mut raw = Raw::default();

    let req = Request::new(text, 0, usize::MAX, &c.code, false);
    let mut it = SearchIter { req, state: State::default() };
    let started = Instant::now();
    loop {
        if started.elapsed().as_secs_f64() > seconds {
            return Err(format!("still running after {:.0} ms", seconds * 1000.0));
        }
        if it.next().is_none() {
            break;
        }
        let (s, e) = (it.state.start, it.state.cursor.position);
        let groups: Vec<Option<(usize, usize)>> = (0..c.groups)
            .map(|g| {
                let (a, b) = it.state.marks.get(g);
                a.zip(b)
            })
            .collect();
        if let (Some(o), Some(p)) = (out.as_mut(), pieces) {
            o.push_str(&piece(last, s));
            o.push_str(&template::expand(p, &|i| {
                if i == 0 {
                    Some(piece(s, e))
                } else {
                    groups.get(i - 1).copied().flatten().map(|(a, b)| piece(a, b))
                }
            }));
            last = e;
        }
        raw.total += 1;
        if raw.matches.len() < MAX_LISTED {
            raw.matches.push(RawMatch { start: s, end: e, groups });
        }
        if raw.total >= MAX_COUNT {
            raw.more = true;
            break;
        }
    }
    if let Some(mut o) = out {
        o.push_str(&piece(last.min(chars.len()), chars.len()));
        raw.replaced = Some(o);
    }
    Ok(raw)
}

#[cfg(test)]
mod tests;
