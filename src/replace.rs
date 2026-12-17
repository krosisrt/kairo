//! Replacement templates — what the replace field means. The same rules run in
//! the app for one document (`ui/src/lib/replaceTemplate.ts`); both are tested
//! from one fixture, `tests/fixtures/replace_template.json`.
//!
//! With regex off the replacement is literal. With regex on:
//!
//! - `$0` / `$&` the whole match; `$1`…`$99`, `${1}` a numbered group (`$12`
//!   is group 12 if there is one, else group 1 and a "2"); `${name}` a named
//!   group; `$$` a dollar sign;
//! - `\n` `\t` `\r` `\\`;
//! - `\U` … `\E` and `\L` … `\E` upper / lower case until `\E`; `\u` / `\l`
//!   the next character;
//! - `\#`, `${#}` a counter from 1 (one per replaced hit); `${#:3}` zero-pads
//!   it to 3 digits.
//!
//! A reference to a group that doesn't exist is kept as typed (`$5` stays
//! `$5`). A group that exists but didn't take part in the match is empty. Any
//! other `\x` is kept as typed.
//!
//! Preserve case shapes the replacement like the text it replaces (all upper,
//! all lower, first letter upper or lower). It is skipped when the template
//! sets case itself.

use regex::{Captures, Regex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaseMode {
    Upper,
    Lower,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Lit(String),
    /// `$1`, `$12` (resolved against the groups the pattern has), or `${12}` (exact).
    Num { digits: String, braced: bool, raw: String },
    Name { name: String, raw: String },
    Whole,
    Counter { width: usize },
    Case(CaseMode),
    /// `\u` (true) or `\l` (false).
    Once(bool),
}

/// A parsed replacement.
#[derive(Debug, Clone)]
pub struct Template {
    parts: Vec<Part>,
    /// Uses `\U` `\L` `\u` `\l` — preserve case then stays out of the way.
    sets_case: bool,
}

/// One match, as a template sees it.
pub trait MatchView {
    /// The matched text.
    fn text(&self) -> &str;
    /// How many numbered groups the pattern has (not counting the whole match).
    fn group_count(&self) -> usize;
    /// Group `i` (1-based); None when it didn't take part.
    fn group(&self, i: usize) -> Option<&str>;
    /// `Some(text or None)` when the pattern has a group called `name`; None when it hasn't.
    fn named(&self, name: &str) -> Option<Option<&str>>;
}

/// A match of a Rust regex.
pub struct RegexMatch<'r, 'h> {
    pub re: &'r Regex,
    pub caps: &'r Captures<'h>,
}

impl MatchView for RegexMatch<'_, '_> {
    fn text(&self) -> &str {
        self.caps.get(0).map_or("", |m| m.as_str())
    }
    fn group_count(&self) -> usize {
        self.caps.len().saturating_sub(1)
    }
    fn group(&self, i: usize) -> Option<&str> {
        self.caps.get(i).map(|m| m.as_str())
    }
    fn named(&self, name: &str) -> Option<Option<&str>> {
        if self.re.capture_names().any(|n| n == Some(name)) {
            Some(self.caps.name(name).map(|m| m.as_str()))
        } else {
            None
        }
    }
}

fn is_name(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Template {
    pub fn parse(src: &str, regex: bool) -> Self {
        if !regex {
            let parts = if src.is_empty() { vec![] } else { vec![Part::Lit(src.to_string())] };
            return Template { parts, sets_case: false };
        }
        let mut parts: Vec<Part> = Vec::new();
        let mut sets_case = false;
        fn lit(parts: &mut Vec<Part>, s: &str) {
            if let Some(Part::Lit(last)) = parts.last_mut() {
                last.push_str(s);
            } else {
                parts.push(Part::Lit(s.to_string()));
            }
        }
        let chars: Vec<char> = src.chars().collect();
        let at = |i: usize| chars.get(i).copied();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '$' {
                match at(i + 1) {
                    Some('$') => {
                        lit(&mut parts, "$");
                        i += 2;
                        continue;
                    }
                    Some('&') => {
                        parts.push(Part::Whole);
                        i += 2;
                        continue;
                    }
                    Some(d) if d.is_ascii_digit() => {
                        let two = at(i + 2).is_some_and(|d2| d2.is_ascii_digit());
                        let digits: String = chars[i + 1..i + (if two { 3 } else { 2 })].iter().collect();
                        let len = digits.len();
                        parts.push(Part::Num { raw: format!("${digits}"), digits, braced: false });
                        i += 1 + len;
                        continue;
                    }
                    Some('{') => {
                        if let Some(rel) = chars[i + 2..].iter().position(|&ch| ch == '}') {
                            let close = i + 2 + rel;
                            let inner: String = chars[i + 2..close].iter().collect();
                            let raw: String = chars[i..=close].iter().collect();
                            if !inner.is_empty() && inner.chars().all(|ch| ch.is_ascii_digit()) {
                                parts.push(Part::Num { digits: inner, braced: true, raw });
                            } else if inner == "#" {
                                parts.push(Part::Counter { width: 0 });
                            } else if let Some(w) = inner
                                .strip_prefix("#:")
                                .filter(|w| (1..=2).contains(&w.len()) && w.chars().all(|ch| ch.is_ascii_digit()))
                            {
                                parts.push(Part::Counter { width: w.parse().unwrap_or(0) });
                            } else if is_name(&inner) {
                                parts.push(Part::Name { name: inner, raw });
                            } else {
                                lit(&mut parts, &raw);
                            }
                            i = close + 1;
                            continue;
                        }
                    }
                    _ => {}
                }
                lit(&mut parts, "$");
                i += 1;
                continue;
            }
            if c == '\\' {
                match at(i + 1) {
                    Some('n') => lit(&mut parts, "\n"),
                    Some('t') => lit(&mut parts, "\t"),
                    Some('r') => lit(&mut parts, "\r"),
                    Some('\\') => lit(&mut parts, "\\"),
                    Some('#') => parts.push(Part::Counter { width: 0 }),
                    Some('U') => {
                        parts.push(Part::Case(CaseMode::Upper));
                        sets_case = true;
                    }
                    Some('L') => {
                        parts.push(Part::Case(CaseMode::Lower));
                        sets_case = true;
                    }
                    Some('E') => parts.push(Part::Case(CaseMode::None)),
                    Some('u') => {
                        parts.push(Part::Once(true));
                        sets_case = true;
                    }
                    Some('l') => {
                        parts.push(Part::Once(false));
                        sets_case = true;
                    }
                    Some(other) => {
                        let mut s = String::from('\\');
                        s.push(other);
                        lit(&mut parts, &s);
                    }
                    None => {
                        lit(&mut parts, "\\");
                        i += 1;
                        continue;
                    }
                }
                i += 2;
                continue;
            }
            let mut buf = [0u8; 4];
            lit(&mut parts, c.encode_utf8(&mut buf));
            i += 1;
        }
        Template { parts, sets_case }
    }

    /// The template's text for one match; `counter` counts replaced hits from 1.
    pub fn expand(&self, m: &dyn MatchView, counter: usize) -> String {
        let mut out = String::new();
        let mut mode = CaseMode::None;
        let mut once: Option<bool> = None;
        let count = m.group_count();
        let mut emit = |s: &str, mode: CaseMode, once: &mut Option<bool>| {
            if s.is_empty() {
                return;
            }
            let s = match mode {
                CaseMode::Upper => s.to_uppercase(),
                CaseMode::Lower => s.to_lowercase(),
                CaseMode::None => s.to_string(),
            };
            match once.take() {
                Some(up) => {
                    let mut chars = s.chars();
                    if let Some(f) = chars.next() {
                        if up {
                            out.extend(f.to_uppercase());
                        } else {
                            out.extend(f.to_lowercase());
                        }
                    }
                    out.push_str(chars.as_str());
                }
                None => out.push_str(&s),
            }
        };
        for p in &self.parts {
            match p {
                Part::Lit(s) => emit(s.as_str(), mode, &mut once),
                Part::Whole => emit(m.text(), mode, &mut once),
                Part::Counter { width } => {
                    let w = *width;
                    emit(&format!("{counter:0w$}"), mode, &mut once)
                }
                Part::Case(c) => mode = *c,
                Part::Once(up) => once = Some(*up),
                Part::Name { name, raw } => match m.named(name) {
                    Some(g) => emit(g.unwrap_or(""), mode, &mut once),
                    None => emit(raw.as_str(), mode, &mut once),
                },
                Part::Num { digits, braced, raw } => {
                    let whole: usize = digits.parse().unwrap_or(usize::MAX);
                    if *braced || digits.len() == 1 {
                        if whole == 0 {
                            emit(m.text(), mode, &mut once);
                        } else if whole <= count {
                            emit(m.group(whole).unwrap_or(""), mode, &mut once);
                        } else {
                            emit(raw.as_str(), mode, &mut once);
                        }
                    } else if (1..=count).contains(&whole) {
                        emit(m.group(whole).unwrap_or(""), mode, &mut once);
                    } else {
                        // `$12` without a group 12: group 1, then a literal "2".
                        let one = (digits.as_bytes()[0] - b'0') as usize;
                        let tail = &digits[1..];
                        if one == 0 {
                            emit(m.text(), mode, &mut once);
                            emit(tail, mode, &mut once);
                        } else if one <= count {
                            emit(m.group(one).unwrap_or(""), mode, &mut once);
                            emit(tail, mode, &mut once);
                        } else {
                            emit(raw.as_str(), mode, &mut once);
                        }
                    }
                }
            }
        }
        out
    }

    /// The replacement for one match.
    pub fn replacement(&self, m: &dyn MatchView, counter: usize, keep_case: bool) -> String {
        let s = self.expand(m, counter);
        if keep_case && !self.sets_case {
            preserve_case(m.text(), &s)
        } else {
            s
        }
    }
}

fn upper_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(f) => f.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `replacement` shaped like `matched`: all upper, all lower, or its first letter's case.
pub fn preserve_case(matched: &str, replacement: &str) -> String {
    if replacement.is_empty() {
        return String::new();
    }
    let letters: String = matched.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return replacement.to_string();
    }
    let upper = letters.to_uppercase();
    let lower = letters.to_lowercase();
    if upper == lower {
        return replacement.to_string(); // a script without case
    }
    if letters == upper && letters.chars().count() > 1 {
        return replacement.to_uppercase();
    }
    if letters == lower {
        return replacement.to_lowercase();
    }
    let f = letters.chars().next().unwrap_or(' ');
    if f.is_uppercase() {
        upper_first(replacement)
    } else {
        lower_first(replacement)
    }
}

/// Replace every non-empty match of `re` in `text`. Returns the new text and how many were replaced.
pub fn replace_all(text: &str, re: &Regex, tpl: &Template, keep_case: bool) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut count = 0;
    for caps in re.captures_iter(text) {
        let Some(whole) = caps.get(0) else { continue };
        if whole.is_empty() {
            continue;
        }
        count += 1;
        out.push_str(&text[last..whole.start()]);
        out.push_str(&tpl.replacement(&RegexMatch { re, caps: &caps }, count, keep_case));
        last = whole.end();
    }
    out.push_str(&text[last..]);
    (out, count)
}

/// A match without groups (a hit of a term, or one merged from several).
pub struct PlainMatch<'a>(pub &'a str);

impl MatchView for PlainMatch<'_> {
    fn text(&self) -> &str {
        self.0
    }
    fn group_count(&self) -> usize {
        0
    }
    fn group(&self, _i: usize) -> Option<&str> {
        None
    }
    fn named(&self, _name: &str) -> Option<Option<&str>> {
        None
    }
}

/// Where a hit is: line from 1, column from 0 in UTF-16 units (as Find All reports it).
pub type HitAt = (u32, u32);

/// The result of replacing a search's hits in one text.
#[derive(Debug)]
pub struct Replaced {
    pub text: String,
    /// Hits replaced.
    pub count: usize,
}

/// Replace a Find All's hits in `text`, the file's text as it is now.
/// `ranges` are the hits found in it now (see `find::doc_ranges`);
/// `matchers` give a regex's groups.
///
/// `expected` is what the search found in this file: how many hits, and where
/// the ones it listed are. If the text no longer has exactly those, it changed
/// since the search and nothing is replaced (Err, with the reason). Hits at
/// `skip` are left alone. `counter` numbers the replaced hits (`\#`) and
/// carries on from file to file.
#[allow(clippy::too_many_arguments)]
pub fn replace_hits(
    text: &str,
    ranges: &[(usize, usize)],
    matchers: &[Regex],
    expected_total: usize,
    expected_listed: &[HitAt],
    skip: &std::collections::HashSet<HitAt>,
    tpl: &Template,
    keep_case: bool,
    counter: &mut usize,
) -> Result<Replaced, String> {
    if ranges.len() != expected_total {
        return Err("Changed since the search".into());
    }
    // Where each hit is, checked against the search before anything changes.
    let bytes = text.as_bytes();
    let mut places: Vec<HitAt> = Vec::with_capacity(ranges.len());
    let mut line = 1u32;
    let mut counted_to = 0;
    for &(start, _) in ranges {
        line += memchr::memchr_iter(b'\n', &bytes[counted_to..start]).count() as u32;
        counted_to = start;
        let ls = memchr::memrchr(b'\n', &bytes[..start]).map_or(0, |p| p + 1);
        places.push((line, text[ls..start].encode_utf16().count() as u32));
    }
    if expected_listed.iter().zip(&places).any(|(want, at)| want != at) {
        return Err("Changed since the search".into());
    }

    let regex = if matchers.len() == 1 { Some(&matchers[0]) } else { None };
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut count = 0;
    for (&(start, end), at) in ranges.iter().zip(&places) {
        if skip.contains(at) {
            continue;
        }
        *counter += 1;
        count += 1;
        let caps = regex
            .and_then(|re| re.captures_at(text, start))
            .filter(|c| c.get(0).is_some_and(|m| m.start() == start && m.end() == end));
        let new = match (&caps, regex) {
            (Some(c), Some(re)) => tpl.replacement(&RegexMatch { re, caps: c }, *counter, keep_case),
            _ => tpl.replacement(&PlainMatch(&text[start..end]), *counter, keep_case),
        };
        out.push_str(&text[last..start]);
        out.push_str(&new);
        last = end;
    }
    out.push_str(&text[last..]);
    Ok(Replaced { text: out, count })
}

/// An edit to one line, made in Find All's results.
#[derive(Debug, Clone)]
pub struct LineEdit<'a> {
    /// From 1.
    pub line: u32,
    /// The line as the search saw it (without its line ending).
    pub old: &'a str,
    /// What to put there instead (one line).
    pub new: &'a str,
}

/// Apply edits to whole lines of `text`. Every edited line must still read
/// exactly `old` — else nothing changes (Err, with the reason). Line endings,
/// `\r\n` included, are kept. Returns the new text and how many lines changed.
pub fn edit_lines(text: &str, edits: &[LineEdit]) -> Result<(String, usize), String> {
    let mut want: std::collections::BTreeMap<u32, &LineEdit> = std::collections::BTreeMap::new();
    for e in edits {
        if e.new.contains(['\n', '\r']) {
            return Err(format!("Line {}: an edit can't add line breaks", e.line));
        }
        want.insert(e.line, e);
    }
    let mut out = String::with_capacity(text.len());
    let mut changed = 0;
    let mut n = 0u32;
    let mut rest = text;
    while !rest.is_empty() || n == 0 {
        n += 1;
        let (line, ending, next) = match rest.find('\n') {
            Some(i) => {
                let body = &rest[..i];
                let (b, cr) = match body.strip_suffix('\r') {
                    Some(b) => (b, "\r\n"),
                    None => (body, "\n"),
                };
                (b, cr, &rest[i + 1..])
            }
            None => (rest, "", ""),
        };
        match want.remove(&n) {
            Some(e) => {
                if line != e.old {
                    return Err(format!("Line {n} changed since the search"));
                }
                out.push_str(e.new);
                if e.new != e.old {
                    changed += 1;
                }
            }
            None => out.push_str(line),
        }
        out.push_str(ending);
        rest = next;
        if rest.is_empty() {
            break;
        }
    }
    if let Some((n, _)) = want.into_iter().next() {
        return Err(format!("Line {n} is no longer there"));
    }
    Ok((out, changed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::RegexBuilder;

    #[test]
    fn shared_fixture() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/replace_template.json")).expect("fixture parses");
        let cases = fixture["cases"].as_array().expect("cases");
        assert!(!cases.is_empty());
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let flag = |k: &str, default: bool| c[k].as_bool().unwrap_or(default);
            let re = RegexBuilder::new(c["pattern"].as_str().unwrap())
                .case_insensitive(flag("ignoreCase", false))
                .multi_line(true)
                .build()
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let tpl = Template::parse(c["template"].as_str().unwrap(), flag("regex", true));
            let (got, _) = replace_all(c["input"].as_str().unwrap(), &re, &tpl, flag("preserveCase", false));
            assert_eq!(got, c["expected"].as_str().unwrap(), "case: {name}");
        }
    }

    #[test]
    fn preserve_case_shapes() {
        assert_eq!(preserve_case("THRESHOLD", "limit"), "LIMIT");
        assert_eq!(preserve_case("Threshold", "limit"), "Limit");
        assert_eq!(preserve_case("threshold", "Limit"), "limit");
        assert_eq!(preserve_case("tHreshold", "Limit"), "limit");
        assert_eq!(preserve_case("Größe", "maß"), "Maß");
    }

    fn terms(q: &str, regex: bool) -> Vec<Regex> {
        crate::search::query_matchers(q, &crate::search::SearchOptions { regex, ..Default::default() }).unwrap()
    }

    #[test]
    fn replaces_a_searchs_hits_with_groups_and_a_running_counter() {
        let text = "a timeout_ms: 30\nb\ntimeout_ms: 5";
        let m = terms(r"timeout_ms:\s*(\d+)", true);
        let tpl = Template::parse("timeout: ${1}ms", true);
        let mut n = 0;
        let r = replace_hits(text, &crate::find::hit_ranges(text, &m), &m, 2, &[(1, 2), (3, 0)], &Default::default(), &tpl, false, &mut n).unwrap();
        assert_eq!(r.text, "a timeout: 30ms\nb\ntimeout: 5ms");
        assert_eq!((r.count, n), (2, 2));
        // The counter carries on into the next file.
        let x = terms("x", false);
        let r = replace_hits("x x", &crate::find::hit_ranges("x x", &x), &x, 2, &[], &Default::default(), &Template::parse("\\#", true), false, &mut n).unwrap();
        assert_eq!(r.text, "3 4");
    }

    #[test]
    fn skips_hits_left_out() {
        let skip: std::collections::HashSet<HitAt> = [(1, 4)].into_iter().collect();
        let mut n = 0;
        let cat = terms("cat", false);
        let r = replace_hits("cat cat cat", &crate::find::hit_ranges("cat cat cat", &cat), &cat, 3, &[], &skip, &Template::parse("dog", false), false, &mut n).unwrap();
        assert_eq!(r.text, "dog cat dog");
        assert_eq!(r.count, 2);
    }

    #[test]
    fn refuses_a_text_that_changed_since_the_search() {
        let mut n = 0;
        let tpl = Template::parse("y", false);
        let m = terms("cat", false);
        let none = Default::default();
        let r = |t: &str| crate::find::hit_ranges(t, &m);
        assert!(replace_hits("cat cat", &r("cat cat"), &m, 3, &[], &none, &tpl, false, &mut n).is_err());
        assert!(replace_hits("cat\ncat", &r("cat\ncat"), &m, 2, &[(1, 0), (1, 4)], &none, &tpl, false, &mut n).is_err());
        assert_eq!(n, 0);
    }

    #[test]
    fn edits_whole_lines_keeping_line_endings() {
        let text = "a = 1\r\nb = 2\r\nc = 3";
        let (out, n) = edit_lines(text, &[LineEdit { line: 2, old: "b = 2", new: "b = 20" }, LineEdit { line: 3, old: "c = 3", new: "c = 3" }]).unwrap();
        assert_eq!(out, "a = 1\r\nb = 20\r\nc = 3");
        assert_eq!(n, 1);
        assert!(edit_lines(text, &[LineEdit { line: 1, old: "a = 9", new: "x" }]).is_err());
        assert!(edit_lines(text, &[LineEdit { line: 7, old: "", new: "x" }]).is_err());
        assert!(edit_lines(text, &[LineEdit { line: 1, old: "a = 1", new: "x\ny" }]).is_err());
        assert_eq!(edit_lines("one\ntwo\n", &[LineEdit { line: 2, old: "two", new: "2" }]).unwrap().0, "one\n2\n");
    }

    #[test]
    fn counts_replacements() {
        let re = Regex::new("a").unwrap();
        let (text, n) = replace_all("banana", &re, &Template::parse("o", true), false);
        assert_eq!((text.as_str(), n), ("bonono", 3));
    }
}
