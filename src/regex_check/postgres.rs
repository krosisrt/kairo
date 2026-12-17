//! PostgreSQL's regex engine (compiled from its C sources, see postgres/README.md),
//! as `~`, `regexp_matches(…, 'g')` and `regexp_replace(…, 'g')` use it.

use super::template::{expand, Ref, Style};
use super::{Flags, Raw, RawMatch, RawOutcome, Unit, MAX_COUNT, MAX_LISTED};
use std::os::raw::{c_char, c_int, c_long};
use std::sync::Mutex;

pub(crate) const VERSION: &str = "PostgreSQL 18.7 regex engine (Unicode character classes)";

#[repr(C)]
struct PgRegex {
    _private: [u8; 0],
}

extern "C" {
    fn kairo_pg_compile(
        pattern: *const u32,
        len: usize,
        flags: c_int,
        out: *mut *mut PgRegex,
        nsub: *mut usize,
        errbuf: *mut c_char,
        errlen: usize,
    ) -> c_int;
    fn kairo_pg_exec(
        re: *mut PgRegex,
        text: *const u32,
        len: usize,
        start: usize,
        nmatch: usize,
        so_eo: *mut c_long,
        seconds: f64,
        errbuf: *mut c_char,
        errlen: usize,
    ) -> c_int;
    fn kairo_pg_free(re: *mut PgRegex);
}

// Compile flags (src/include/regex/regex.h).
const REG_ADVANCED: c_int = 0o3;
const REG_ICASE: c_int = 0o10;
const REG_EXPANDED: c_int = 0o40;
const REG_NLSTOP: c_int = 0o100;
const REG_NLANCH: c_int = 0o200;

/// The engine keeps a shared character-class cache: one call at a time.
static LOCK: Mutex<()> = Mutex::new(());

fn message(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    format!("invalid regular expression: {}", String::from_utf8_lossy(&buf[..end]))
}

/// PostgreSQL's flags for the checker's: `.` stops at a newline unless s
/// (REG_NLSTOP, its 'p' mode); `^` and `$` work per line with m (REG_NLANCH,
/// its 'w' mode); both is its 'n' mode.
pub(crate) fn pg_flags(flags: Flags) -> c_int {
    let mut f = REG_ADVANCED;
    if flags.i {
        f |= REG_ICASE;
    }
    if flags.x {
        f |= REG_EXPANDED;
    }
    if !flags.s {
        f |= REG_NLSTOP;
    }
    if flags.m {
        f |= REG_NLANCH;
    }
    f
}

pub(crate) fn run(pattern: &str, flags: Flags, text: &str, replace: Option<&str>, seconds: f64) -> RawOutcome {
    let version = VERSION.to_string();
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let pat: Vec<u32> = pattern.chars().map(|c| c as u32).collect();
    let chars: Vec<u32> = text.chars().map(|c| c as u32).collect();
    let mut errbuf = vec![0u8; 512];
    let mut re: *mut PgRegex = std::ptr::null_mut();
    let mut nsub = 0usize;
    // SAFETY: buffers are valid for the lengths given; the engine fills `re` on success.
    let rc = unsafe {
        kairo_pg_compile(pat.as_ptr(), pat.len(), pg_flags(flags), &mut re, &mut nsub, errbuf.as_mut_ptr() as *mut c_char, errbuf.len())
    };
    if rc != 0 {
        return RawOutcome::Rejected { version, message: message(&errbuf), at: None };
    }
    struct Free(*mut PgRegex);
    impl Drop for Free {
        fn drop(&mut self) {
            // SAFETY: compiled above, freed once.
            unsafe { kairo_pg_free(self.0) };
        }
    }
    let _free = Free(re);

    let nmatch = nsub + 1;
    let mut so_eo: Vec<c_long> = vec![-1; nmatch * 2];
    let mut raw = Raw { version: version.clone(), names: vec![None; nmatch], ..Default::default() };
    let mut out = replace.map(|_| String::new());
    let mut last = 0usize;
    let piece = |a: usize, b: usize| chars[a..b].iter().filter_map(|&c| char::from_u32(c)).collect::<String>();
    let started = std::time::Instant::now();
    let mut start = 0usize;
    while start <= chars.len() {
        let left = seconds - started.elapsed().as_secs_f64();
        if left <= 0.0 {
            return RawOutcome::Stopped { version, reason: format!("still running after {:.0} ms", seconds * 1000.0) };
        }
        // SAFETY: so_eo holds 2 × nmatch longs; text and errbuf are valid.
        let rc = unsafe {
            kairo_pg_exec(re, chars.as_ptr(), chars.len(), start, nmatch, so_eo.as_mut_ptr(), left, errbuf.as_mut_ptr() as *mut c_char, errbuf.len())
        };
        match rc {
            0 => {}
            1 => break,
            -2 => return RawOutcome::Stopped { version, reason: format!("still running after {:.0} ms; the search was stopped", seconds * 1000.0) },
            _ => return RawOutcome::Failed { version, message: message(&errbuf) },
        }
        let (s, e) = (so_eo[0] as usize, so_eo[1] as usize);
        let groups: Vec<Option<(usize, usize)>> = (1..nmatch)
            .map(|i| (so_eo[2 * i] >= 0).then(|| (so_eo[2 * i] as usize, so_eo[2 * i + 1] as usize)))
            .collect();
        if let (Some(o), Some(t)) = (out.as_mut(), replace) {
            o.push_str(&piece(last, s));
            o.push_str(&expand(t, Style::Postgres, &|r| match r {
                Ref::Num(0) => Some(piece(s, e)),
                Ref::Num(n) => groups.get(n - 1).copied().flatten().map(|(a, b)| piece(a, b)),
                Ref::Name(_) => None,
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
        // As regexp_matches(…, 'g'): an empty match moves on by one character.
        start = if e > s { e } else { e + 1 };
    }
    if let Some(mut o) = out {
        o.push_str(&piece(last.min(chars.len()), chars.len()));
        raw.replaced = Some(o);
    }
    RawOutcome::Ok(raw, Unit::CodePoints)
}

// ── Character classes for the C side (regc_pg_locale.c) ─────────────────────

fn is_punct(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_punctuation();
    }
    !c.is_alphanumeric() && !c.is_whitespace() && !c.is_control() && !matches!(c as u32, 0xE000..=0xF8FF)
}

/// Unicode properties for the engine's character classes (what = KAIRO_UC_*).
#[no_mangle]
pub extern "C" fn kairo_uc_is(c: u32, what: c_int) -> c_int {
    let Some(ch) = char::from_u32(c) else { return 0 };
    let yes = match what {
        1 => ch.is_ascii_digit() || is_decimal_digit(ch),
        2 => ch.is_alphabetic(),
        3 => ch.is_alphanumeric(),
        4 => ch.is_uppercase(),
        5 => ch.is_lowercase(),
        6 => !ch.is_whitespace() && !ch.is_control(),
        7 => !ch.is_control() && (ch == ' ' || !ch.is_whitespace() || ch == '\u{a0}'),
        8 => is_punct(ch),
        9 => ch.is_whitespace(),
        _ => false,
    };
    yes as c_int
}

/// Unicode decimal digits (General Category Nd): runs of ten, from 0 to 9.
fn is_decimal_digit(ch: char) -> bool {
    // The zero of each Nd block (Unicode 15). Digits are zero..=zero+9.
    const ZEROS: &[u32] = &[
        0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6, 0x0D66, 0x0DE6,
        0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0,
        0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10, 0x104A0, 0x10D30, 0x11066,
        0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450, 0x114D0, 0x11650, 0x116C0, 0x11730, 0x118E0, 0x11950, 0x11C50,
        0x11D50, 0x11DA0, 0x11F50, 0x16A60, 0x16AC0, 0x16B50, 0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140,
        0x1E2F0, 0x1E4F0, 0x1E950, 0x1FBF0,
    ];
    let c = ch as u32;
    ZEROS.iter().any(|&z| c >= z && c <= z + 9)
}

/// Upper (upper != 0) or lower case of a character, when it is one character.
#[no_mangle]
pub extern "C" fn kairo_uc_case(c: u32, upper: c_int) -> u32 {
    let Some(ch) = char::from_u32(c) else { return c };
    let mut it: Box<dyn Iterator<Item = char>> = if upper != 0 { Box::new(ch.to_uppercase()) } else { Box::new(ch.to_lowercase()) };
    match (it.next(), it.next()) {
        (Some(one), None) => one as u32,
        _ => c,
    }
}
