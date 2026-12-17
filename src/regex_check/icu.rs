//! ICU's regex engine (Swift's NSRegularExpression, much of macOS), from the
//! copy every Mac has: /usr/lib/libicucore.dylib. Nothing to install. On
//! other systems the column says it is macOS-only.

use super::{Flags, RawOutcome};

pub(crate) const VERSION: &str = "ICU (macOS libicucore)";

#[cfg(not(target_os = "macos"))]
pub(crate) fn run(_pattern: &str, _flags: Flags, _text: &str, _replace: Option<&str>, _seconds: f64) -> RawOutcome {
    RawOutcome::NotInstalled { hint: "ICU is checked through macOS's own copy; not available on this system.".into() }
}

#[cfg(target_os = "macos")]
pub(crate) fn run(pattern: &str, flags: Flags, text: &str, replace: Option<&str>, seconds: f64) -> RawOutcome {
    mac::run(pattern, flags, text, replace, seconds)
}

#[cfg(target_os = "macos")]
mod mac {
    use super::super::{Flags, Raw, RawMatch, RawOutcome, Unit, MAX_COUNT, MAX_LISTED};
    use super::VERSION;
    use std::ffi::CStr;
    use std::os::raw::{c_char, c_int};

    type UErrorCode = c_int;
    type UChar = u16;

    #[repr(C)]
    struct URegex {
        _private: [u8; 0],
    }

    #[repr(C)]
    struct UParseError {
        line: i32,
        offset: i32,
        pre_context: [UChar; 16],
        post_context: [UChar; 16],
    }

    // Apple's libicucore exports the C API without version suffixes.
    #[link(name = "icucore")]
    extern "C" {
        fn uregex_open(pattern: *const UChar, len: i32, flags: u32, pe: *mut UParseError, status: *mut UErrorCode) -> *mut URegex;
        fn uregex_close(re: *mut URegex);
        fn uregex_setText(re: *mut URegex, text: *const UChar, len: i32, status: *mut UErrorCode);
        fn uregex_setTimeLimit(re: *mut URegex, limit: i32, status: *mut UErrorCode);
        fn uregex_findNext(re: *mut URegex, status: *mut UErrorCode) -> i8;
        fn uregex_start(re: *mut URegex, group: i32, status: *mut UErrorCode) -> i32;
        fn uregex_end(re: *mut URegex, group: i32, status: *mut UErrorCode) -> i32;
        fn uregex_groupCount(re: *mut URegex, status: *mut UErrorCode) -> i32;
        fn uregex_replaceAll(
            re: *mut URegex,
            replacement: *const UChar,
            len: i32,
            dest: *mut UChar,
            cap: i32,
            status: *mut UErrorCode,
        ) -> i32;
        fn uregex_reset(re: *mut URegex, index: i32, status: *mut UErrorCode);
        fn u_errorName(code: UErrorCode) -> *const c_char;
    }

    const UREGEX_CASE_INSENSITIVE: u32 = 2;
    const UREGEX_COMMENTS: u32 = 4;
    const UREGEX_MULTILINE: u32 = 8;
    const UREGEX_DOTALL: u32 = 32;
    const UREGEX_UWORD: u32 = 256;
    const U_BUFFER_OVERFLOW_ERROR: UErrorCode = 15;
    const U_REGEX_STACK_OVERFLOW: UErrorCode = 66321;
    const U_REGEX_TIME_OUT: UErrorCode = 66322;

    fn failed(s: UErrorCode) -> bool {
        s > 0
    }

    fn name(s: UErrorCode) -> String {
        // SAFETY: u_errorName returns a static C string for any code.
        unsafe { CStr::from_ptr(u_errorName(s)) }.to_string_lossy().into_owned()
    }

    /// "U_REGEX_MISSING_CLOSE_BRACKET" → "missing close bracket"
    fn readable(s: UErrorCode) -> String {
        name(s).trim_start_matches("U_REGEX_").trim_start_matches("U_").replace('_', " ").to_lowercase()
    }

    struct Re(*mut URegex);
    impl Drop for Re {
        fn drop(&mut self) {
            // SAFETY: opened by uregex_open, closed once.
            unsafe { uregex_close(self.0) };
        }
    }

    pub(super) fn run(pattern: &str, flags: Flags, text: &str, replace: Option<&str>, seconds: f64) -> RawOutcome {
        let version = VERSION.to_string();
        let pat: Vec<u16> = pattern.encode_utf16().collect();
        let txt: Vec<u16> = text.encode_utf16().collect();
        let mut f = 0u32;
        if flags.i {
            f |= UREGEX_CASE_INSENSITIVE;
        }
        if flags.x {
            f |= UREGEX_COMMENTS;
        }
        if flags.m {
            f |= UREGEX_MULTILINE;
        }
        if flags.s {
            f |= UREGEX_DOTALL;
        }
        if flags.u {
            f |= UREGEX_UWORD;
        }
        let mut status: UErrorCode = 0;
        let mut pe = UParseError { line: 0, offset: 0, pre_context: [0; 16], post_context: [0; 16] };
        // SAFETY: pattern buffer valid for its length; status and pe are out-parameters.
        let raw = unsafe { uregex_open(pat.as_ptr(), pat.len() as i32, f, &mut pe, &mut status) };
        if failed(status) || raw.is_null() {
            let at = (pe.offset >= 0).then(|| String::from_utf16_lossy(&pat[..(pe.offset as usize).min(pat.len())]).chars().count());
            return RawOutcome::Rejected { version, message: readable(status), at };
        }
        let re = Re(raw);
        // SAFETY: re is open; txt outlives every use of re below (both live to the end of run).
        unsafe {
            uregex_setText(re.0, txt.as_ptr(), txt.len() as i32, &mut status);
            // ICU's limit is in "steps" of roughly a millisecond.
            uregex_setTimeLimit(re.0, ((seconds * 1000.0) as i32).max(10), &mut status);
        }
        let groups = unsafe { uregex_groupCount(re.0, &mut status) }.max(0) as usize;
        let mut out = Raw { version: version.clone(), names: vec![None; groups + 1], ..Default::default() };
        loop {
            let mut st: UErrorCode = 0;
            let found = unsafe { uregex_findNext(re.0, &mut st) } != 0;
            if st == U_REGEX_TIME_OUT || st == U_REGEX_STACK_OVERFLOW {
                return RawOutcome::Stopped { version, reason: readable(st) };
            }
            if failed(st) {
                return RawOutcome::Failed { version, message: readable(st) };
            }
            if !found {
                break;
            }
            let span = |g: i32| -> Option<(usize, usize)> {
                let mut s2: UErrorCode = 0;
                let a = unsafe { uregex_start(re.0, g, &mut s2) };
                let b = unsafe { uregex_end(re.0, g, &mut s2) };
                (!failed(s2) && a >= 0).then(|| (a as usize, b as usize))
            };
            let (s, e) = span(0).unwrap_or((0, 0));
            out.total += 1;
            if out.matches.len() < MAX_LISTED {
                out.matches.push(RawMatch { start: s, end: e, groups: (1..=groups as i32).map(span).collect() });
            }
            if out.total >= MAX_COUNT {
                out.more = true;
                break;
            }
        }
        if let Some(rep) = replace {
            let r16: Vec<u16> = rep.encode_utf16().collect();
            let mut st: UErrorCode = 0;
            unsafe { uregex_reset(re.0, 0, &mut st) };
            // First call measures, second fills.
            let need = unsafe { uregex_replaceAll(re.0, r16.as_ptr(), r16.len() as i32, std::ptr::null_mut(), 0, &mut st) };
            if st == U_BUFFER_OVERFLOW_ERROR || !failed(st) {
                let mut buf = vec![0u16; need.max(0) as usize + 1];
                let mut st2: UErrorCode = 0;
                unsafe { uregex_reset(re.0, 0, &mut st2) };
                let n = unsafe { uregex_replaceAll(re.0, r16.as_ptr(), r16.len() as i32, buf.as_mut_ptr(), buf.len() as i32, &mut st2) };
                out.replaced = Some(if failed(st2) {
                    format!("(the replacement failed: {})", readable(st2))
                } else {
                    String::from_utf16_lossy(&buf[..(n.max(0) as usize).min(buf.len())])
                });
            } else {
                out.replaced = Some(format!("(the replacement failed: {})", readable(st)));
            }
        }
        RawOutcome::Ok(out, Unit::Utf16)
    }
}
