//! Engines compiled into the app: Rust `regex` (also standing in for Go's RE2),
//! PCRE2 and the system's POSIX `regcomp` (also standing in for GNU grep/sed
//! on macOS, through its "enhanced" mode).

use super::offsets::byte_to_char;
use super::template::{expand, Ref, Style};
use super::{Engine, Flags, Raw, RawMatch, RawOutcome, Unit, MAX_COUNT, MAX_LISTED};


pub(crate) fn version(engine: Engine) -> String {
    match engine {
        Engine::Rust => "regex 1.12".into(),
        Engine::Go => "≈ Rust regex 1.12 (RE2 syntax)".into(),
        Engine::Pcre2 => {
            let (a, b) = pcre2::version();
            format!("PCRE2 {a}.{b}")
        }
        Engine::PosixEre | Engine::PosixBre => posix_version().into(),
        Engine::GnuEre | Engine::GnuBre => gnu_version().into(),
        Engine::Postgres => super::postgres::VERSION.into(),
        Engine::Icu => super::icu::VERSION.into(),
        Engine::Python => super::python::VERSION.into(),
        _ => String::new(),
    }
}

fn gnu_version() -> &'static str {
    if cfg!(target_os = "linux") {
        "glibc (GNU), C locale: byte by byte"
    } else if cfg!(target_os = "macos") {
        "≈ macOS libc in enhanced mode (\\w \\s \\b \\< \\>), C locale"
    } else {
        "≈ system libc"
    }
}

fn posix_version() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS libc (BSD), C locale: byte by byte"
    } else if cfg!(target_os = "linux") {
        "glibc, C locale: byte by byte"
    } else {
        "system libc"
    }
}

pub(crate) fn run(engine: Engine, pattern: &str, flags: Flags, text: &str, replace: Option<&str>, timeout: std::time::Duration) -> RawOutcome {
    match engine {
        Engine::Postgres => super::postgres::run(pattern, flags, text, replace, timeout.as_secs_f64()),
        Engine::Icu => super::icu::run(pattern, flags, text, replace, timeout.as_secs_f64()),
        Engine::Python => super::python::run(pattern, flags, text, replace, timeout.as_secs_f64()),
        Engine::Rust | Engine::Go => run_rust(engine, pattern, flags, text, replace),
        Engine::Pcre2 => run_pcre2(pattern, flags, text, replace),
        Engine::PosixEre => run_posix(engine, pattern, flags, text, replace, true, false),
        Engine::PosixBre => run_posix(engine, pattern, flags, text, replace, false, false),
        Engine::GnuEre => run_posix(engine, pattern, flags, text, replace, true, true),
        Engine::GnuBre => run_posix(engine, pattern, flags, text, replace, false, true),
        _ => RawOutcome::Failed { version: String::new(), message: "not a built-in engine".into() },
    }
}

/// Collects matches (listed up to MAX_LISTED, counted up to MAX_COUNT) and builds the replaced text.
struct Collector<'t> {
    text: &'t str,
    raw: Raw,
    out: Option<String>,
    last: usize,
}

impl<'t> Collector<'t> {
    fn new(text: &'t str, version: String, names: Vec<Option<String>>, replacing: bool) -> Self {
        Collector {
            text,
            raw: Raw { version, names, ..Default::default() },
            out: replacing.then(String::new),
            last: 0,
        }
    }

    /// False once counting should stop.
    fn push(&mut self, start: usize, end: usize, groups: Vec<Option<(usize, usize)>>, replacement: Option<String>) -> bool {
        if let (Some(out), Some(rep)) = (self.out.as_mut(), replacement) {
            out.push_str(&String::from_utf8_lossy(&self.text.as_bytes()[self.last.min(start)..start]));
            out.push_str(&rep);
            self.last = end;
        }
        self.raw.total += 1;
        if self.raw.matches.len() < MAX_LISTED {
            self.raw.matches.push(RawMatch { start, end, groups });
        }
        if self.raw.total >= MAX_COUNT {
            self.raw.more = true;
            return false;
        }
        true
    }

    fn finish(mut self) -> Raw {
        if let Some(mut out) = self.out.take() {
            out.push_str(&String::from_utf8_lossy(&self.text.as_bytes()[self.last.min(self.text.len())..]));
            self.raw.replaced = Some(out);
        }
        self.raw
    }
}

// ── Rust regex (and Go) ──────────────────────────────────────────────────────

fn run_rust(engine: Engine, pattern: &str, flags: Flags, text: &str, replace: Option<&str>) -> RawOutcome {
    let version = version(engine);
    let re = match regex::RegexBuilder::new(pattern)
        .case_insensitive(flags.i)
        .multi_line(flags.m)
        .dot_matches_new_line(flags.s)
        .ignore_whitespace(flags.x)
        .build()
    {
        Ok(re) => re,
        Err(e) => return RawOutcome::Rejected { version, message: e.to_string(), at: None },
    };
    let names = re.capture_names().map(|n| n.map(String::from)).collect();
    let mut col = Collector::new(text, version, names, replace.is_some());
    for caps in re.captures_iter(text) {
        let m = caps.get(0).expect("group 0");
        let groups = (1..caps.len()).map(|i| caps.get(i).map(|g| (g.start(), g.end()))).collect();
        let rep = replace.map(|t| {
            expand(t, Style::Rust, &|r| match r {
                Ref::Num(n) => caps.get(n).map(|g| g.as_str().to_string()),
                Ref::Name(n) => caps.name(n).map(|g| g.as_str().to_string()),
            })
        });
        if !col.push(m.start(), m.end(), groups, rep) {
            break;
        }
    }
    RawOutcome::Ok(col.finish(), Unit::Bytes)
}

// ── PCRE2 ────────────────────────────────────────────────────────────────────

fn run_pcre2(pattern: &str, flags: Flags, text: &str, replace: Option<&str>) -> RawOutcome {
    let version = version(Engine::Pcre2);
    let re = match pcre2::bytes::RegexBuilder::new()
        .caseless(flags.i)
        .multi_line(flags.m)
        .dotall(flags.s)
        .extended(flags.x)
        .utf(true)
        .ucp(flags.u)
        .jit_if_available(true)
        .build(pattern)
    {
        Ok(re) => re,
        Err(e) => {
            let at = e.offset().map(|b| byte_to_char(pattern, b));
            return RawOutcome::Rejected { version, message: e.to_string(), at };
        }
    };
    let names = re.capture_names().to_vec();
    let bytes = text.as_bytes();
    let as_string = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let mut col = Collector::new(text, version.clone(), names, replace.is_some());
    for caps in re.captures_iter(bytes) {
        let caps = match caps {
            Ok(c) => c,
            Err(e) => {
                let msg = e.to_string();
                if msg.contains("limit") {
                    return RawOutcome::Stopped { version, reason: msg };
                }
                return RawOutcome::Failed { version, message: msg };
            }
        };
        let m = caps.get(0).expect("group 0");
        let groups = (1..caps.len()).map(|i| caps.get(i).map(|g| (g.start(), g.end()))).collect();
        let rep = replace.map(|t| {
            expand(t, Style::Pcre2, &|r| match r {
                Ref::Num(n) => caps.get(n).map(|g| as_string(g.as_bytes())),
                Ref::Name(n) => caps.name(n).map(|g| as_string(g.as_bytes())),
            })
        });
        if !col.push(m.start(), m.end(), groups, rep) {
            break;
        }
    }
    RawOutcome::Ok(col.finish(), Unit::Bytes)
}

// ── POSIX (the system's regcomp) ─────────────────────────────────────────────

/// The number of groups regcomp found. `libc` keeps the field private, so it
/// is read at its place in the C struct: after `int re_magic` on macOS (BSD),
/// after six word-sized fields in glibc.
fn re_nsub(re: &libc::regex_t) -> usize {
    let words = re as *const libc::regex_t as *const usize;
    #[cfg(any(target_os = "macos", target_os = "freebsd"))]
    let at = 1;
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let at = 6;
    #[cfg(not(any(target_os = "macos", target_os = "freebsd", all(target_os = "linux", target_env = "gnu"))))]
    return 9;
    // SAFETY: regex_t is at least this many words on these platforms, and regcomp set the field.
    #[allow(unreachable_code)]
    unsafe {
        (*words.add(at)).min(256)
    }
}

/// macOS's REG_ENHANCED: GNU-style \\w \\s \\b \\< \\> and friends (regex.h, 0400).
#[cfg(target_os = "macos")]
const REG_ENHANCED: libc::c_int = 0o400;

fn run_posix(engine: Engine, pattern: &str, flags: Flags, text: &str, replace: Option<&str>, extended: bool, gnu: bool) -> RawOutcome {
    use std::ffi::CString;
    let version = version(engine);
    // glibc's regcomp is GNU's: its extensions are always on. macOS gets
    // close with its enhanced mode.
    let _ = gnu;
    if flags.s || flags.x {
        return RawOutcome::Rejected {
            version,
            message: "POSIX regular expressions have no dot-all (s) or extended (x) mode".into(),
            at: None,
        };
    }
    let (Ok(cpat), Ok(ctext)) = (CString::new(pattern), CString::new(text)) else {
        return RawOutcome::Failed { version, message: "the pattern or the text contains a NUL character".into() };
    };
    let mut cflags = 0;
    if extended {
        cflags |= libc::REG_EXTENDED;
    }
    if flags.i {
        cflags |= libc::REG_ICASE;
    }
    if flags.m {
        cflags |= libc::REG_NEWLINE;
    }
    #[cfg(target_os = "macos")]
    if gnu {
        cflags |= REG_ENHANCED;
    }
    // SAFETY: regex_t is plain data that regcomp fills in; it is freed below.
    let mut re: libc::regex_t = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::regcomp(&mut re, cpat.as_ptr(), cflags) };
    if rc != 0 {
        let mut buf = vec![0u8; 256];
        let n = unsafe { libc::regerror(rc, &re, buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
        buf.truncate(n.saturating_sub(1));
        unsafe { libc::regfree(&mut re) };
        return RawOutcome::Rejected { version, message: String::from_utf8_lossy(&buf).into_owned(), at: None };
    }
    let nsub = re_nsub(&re);
    let mut pm: Vec<libc::regmatch_t> = vec![unsafe { std::mem::zeroed() }; nsub + 1];
    let bytes = text.as_bytes();
    let mut col = Collector::new(text, version, vec![None; nsub + 1], replace.is_some());
    let mut at = 0usize;
    while at <= bytes.len() {
        let eflags = if at > 0 && bytes[at - 1] != b'\n' { libc::REG_NOTBOL } else { 0 };
        // SAFETY: the offset stays inside the NUL-terminated copy of the text.
        let rc = unsafe { libc::regexec(&re, ctext.as_ptr().add(at), pm.len(), pm.as_mut_ptr(), eflags) };
        if rc != 0 {
            break;
        }
        let s = at + pm[0].rm_so as usize;
        let e = at + pm[0].rm_eo as usize;
        let groups: Vec<Option<(usize, usize)>> = pm[1..]
            .iter()
            .map(|g| (g.rm_so >= 0).then(|| (at + g.rm_so as usize, at + g.rm_eo as usize)))
            .collect();
        // In the C locale POSIX matches bytes, so a span may cut a UTF-8 character.
        let piece = |a: usize, b: usize| String::from_utf8_lossy(&bytes[a..b]).into_owned();
        let rep = replace.map(|t| {
            expand(t, Style::Sed, &|r| match r {
                Ref::Num(0) => Some(piece(s, e)),
                Ref::Num(n) => groups.get(n - 1).copied().flatten().map(|(a, b)| piece(a, b)),
                Ref::Name(_) => None,
            })
        });
        if !col.push(s, e, groups, rep) {
            break;
        }
        at = if e > s { e } else { e + 1 };
        while at < bytes.len() && !text.is_char_boundary(at) {
            at += 1;
        }
    }
    unsafe { libc::regfree(&mut re) };
    RawOutcome::Ok(col.finish(), Unit::Bytes)
}
