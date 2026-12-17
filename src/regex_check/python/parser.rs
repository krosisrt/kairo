//! Lib/re/_parser.py (CPython 3.13), line by line: the tokenizer, the
//! recursive-descent parser with its error messages and positions, the
//! width computation, and `parse_template` for replacements.
//!
//! Patterns are handled as code points, as CPython handles a `str`.

use super::constants::*;
use super::unicode::{is_alpha, is_repr_printable, is_xid_continue, is_xid_start};

/// Larger than any width (MAXWIDTH in _parser.py).
pub(crate) const MAXWIDTH: u128 = 1 << 64;

const SPECIAL_CHARS: &str = ".\\[{()*+?^$|";
const REPEAT_CHARS: &str = "*+?{";
const WHITESPACE: &str = " \t\n\r\x0b\x0c";

/// CPython's default recursion limit, and the Python frames below the
/// parser's first _parse_sub (the caller, re.compile, re._compile,
/// _compiler.compile, _parser.parse, for re.compile called from a function).
/// With these, nesting depth fails exactly where CPython 3.13's does: groups
/// at 496 levels, conditionals at 991 (see fixture/gen_cases.py).
const RECURSION_LIMIT: usize = 1000;
const BASE_FRAMES: usize = 6;

/// A Python exception: re.error (re.PatternError) with its position, or one
/// raised without a pattern position (OverflowError, ValueError,
/// RecursionError, IndexError, some re.errors).
#[derive(Debug, Clone)]
pub(crate) struct Error {
    /// `str(e)`: the message, then " at position N" and, for a pattern with
    /// a newline, " (line L, column C)".
    pub text: String,
    /// `e.pos`: a code-point offset.
    pub pos: Option<usize>,
}

impl Error {
    pub(crate) fn at(msg: &str, s: &[char], pos: usize) -> Self {
        let mut text = format!("{msg} at position {pos}");
        if s.contains(&'\n') {
            let before = &s[..pos.min(s.len())];
            let lineno = before.iter().filter(|&&c| c == '\n').count() + 1;
            let colno = match before.iter().rposition(|&c| c == '\n') {
                Some(i) => pos - i,
                None => pos + 1,
            };
            text.push_str(&format!(" (line {lineno}, column {colno})"));
        }
        Error { text, pos: Some(pos) }
    }

    /// An exception without a position.
    pub(crate) fn bare(msg: impl Into<String>) -> Self {
        Error { text: msg.into(), pos: None }
    }
}

pub(crate) type R<T> = Result<T, Error>;

/// Python's `repr()` of a str.
pub(crate) fn py_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for c in s.chars() {
        match c {
            _ if c == quote || c == '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            _ if c.is_ascii() => out.push(c),
            _ if is_repr_printable(c) => out.push(c),
            _ if (c as u32) <= 0xff => out.push_str(&format!("\\x{:02x}", c as u32)),
            _ if (c as u32) <= 0xffff => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push_str(&format!("\\U{:08x}", c as u32)),
        }
    }
    out.push(quote);
    out
}

fn isidentifier(s: &str) -> bool {
    let mut it = s.chars();
    match it.next() {
        Some(c) if is_xid_start(c) => it.all(is_xid_continue),
        _ => false,
    }
}

/// `s.isdecimal() and s.isascii()`.
pub(crate) fn is_ascii_decimal(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `int(s)` for ASCII digits: its decimal spelling, and its value when it fits.
pub(crate) fn int_of(s: &str) -> (String, Option<u64>) {
    let t = s.trim_start_matches('0');
    let t = if t.is_empty() { "0" } else { t };
    (t.to_string(), t.parse::<u64>().ok())
}

// ── Tokenizer ────────────────────────────────────────────────────────────────

/// A token: one character, or a backslash and the character after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tok(pub char, pub Option<char>);

impl Tok {
    pub(crate) fn len(self) -> usize {
        if self.1.is_some() {
            2
        } else {
            1
        }
    }
    /// The token is exactly this one character.
    pub(crate) fn is(self, c: char) -> bool {
        self.0 == c && self.1.is_none()
    }
    /// The escaped character, for a backslash token.
    pub(crate) fn esc(self) -> Option<char> {
        self.1
    }
    /// The single character, for a plain token.
    pub(crate) fn plain(self) -> Option<char> {
        if self.1.is_none() {
            Some(self.0)
        } else {
            None
        }
    }
    fn in_str(self, set: &str) -> bool {
        self.plain().is_some_and(|c| set.contains(c))
    }
}

impl std::fmt::Display for Tok {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)?;
        if let Some(c) = self.1 {
            write!(f, "{c}")?;
        }
        Ok(())
    }
}

pub(crate) struct Tokenizer<'a> {
    pub s: &'a [char],
    index: usize,
    pub next: Option<Tok>,
}

impl<'a> Tokenizer<'a> {
    pub(crate) fn new(s: &'a [char]) -> R<Self> {
        let mut t = Tokenizer { s, index: 0, next: None };
        t.advance()?;
        Ok(t)
    }

    fn advance(&mut self) -> R<()> {
        let index = self.index;
        let Some(&c) = self.s.get(index) else {
            self.next = None;
            return Ok(());
        };
        if c == '\\' {
            let Some(&d) = self.s.get(index + 1) else {
                return Err(Error::at("bad escape (end of pattern)", self.s, self.s.len() - 1));
            };
            self.index = index + 2;
            self.next = Some(Tok(c, Some(d)));
        } else {
            self.index = index + 1;
            self.next = Some(Tok(c, None));
        }
        Ok(())
    }

    pub(crate) fn matches(&mut self, c: char) -> R<bool> {
        if self.next.is_some_and(|t| t.is(c)) {
            self.advance()?;
            return Ok(true);
        }
        Ok(false)
    }

    pub(crate) fn get(&mut self) -> R<Option<Tok>> {
        let this = self.next;
        self.advance()?;
        Ok(this)
    }

    pub(crate) fn next_in(&self, set: &str) -> bool {
        self.next.is_some_and(|t| t.in_str(set))
    }

    fn getwhile(&mut self, n: usize, set: &str) -> R<String> {
        let mut result = String::new();
        for _ in 0..n {
            match self.next.and_then(Tok::plain) {
                Some(c) if set.contains(c) => {
                    result.push(c);
                    self.advance()?;
                }
                _ => break,
            }
        }
        Ok(result)
    }

    pub(crate) fn getuntil(&mut self, terminator: char, name: &str) -> R<String> {
        let mut result = String::new();
        let mut len = 0;
        loop {
            let c = self.next;
            self.advance()?;
            match c {
                None => {
                    if len == 0 {
                        return Err(self.error(&format!("missing {name}"), 0));
                    }
                    return Err(self.error(&format!("missing {terminator}, unterminated name"), len));
                }
                Some(t) if t.is(terminator) => {
                    if len == 0 {
                        return Err(self.error(&format!("missing {name}"), 1));
                    }
                    break;
                }
                Some(t) => {
                    result.push_str(&t.to_string());
                    len += t.len();
                }
            }
        }
        Ok(result)
    }

    pub(crate) fn tell(&self) -> usize {
        self.index - self.next.map_or(0, Tok::len)
    }

    fn seek(&mut self, index: usize) -> R<()> {
        self.index = index;
        self.advance()
    }

    pub(crate) fn error(&self, msg: &str, offset: usize) -> Error {
        Error::at(msg, self.s, self.tell().saturating_sub(offset))
    }

    pub(crate) fn checkgroupname(&self, name: &str, offset: usize) -> R<()> {
        if !isidentifier(name) {
            let msg = format!("bad character in group name {}", py_repr(name));
            return Err(self.error(&msg, name.chars().count() + offset));
        }
        Ok(())
    }
}

// ── Parsed form ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SetItem {
    Negate,
    Literal(u32),
    Range(u32, u32),
    Category(u32),
    // Only made by the compiler's charset optimisation.
    Charset(Vec<u32>),
    BigCharset(Vec<u32>),
    RangeUniIgnore(u32, u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepeatKind {
    Max,
    Min,
    Possessive,
}

#[derive(Debug, Clone)]
pub(crate) enum Op {
    Literal(u32),
    NotLiteral(u32),
    Any,
    In(Vec<SetItem>),
    At(u32),
    Branch(Vec<Vec<Op>>),
    Repeat { kind: RepeatKind, min: u64, max: u64, item: Vec<Op> },
    Subpattern { group: Option<usize>, add: u32, del: u32, p: Vec<Op> },
    Atomic(Vec<Op>),
    Assert { neg: bool, behind: bool, p: Vec<Op> },
    Failure,
    GroupRef(usize),
    GroupRefExists { group: usize, yes: Vec<Op>, no: Option<Vec<Op>> },
}

/// Python's `==` on two parser items: by value for those without a
/// subpattern, by identity (so never) for the others.
fn same(a: &Op, b: &Op) -> bool {
    match (a, b) {
        (Op::Literal(x), Op::Literal(y)) | (Op::NotLiteral(x), Op::NotLiteral(y)) | (Op::At(x), Op::At(y)) => x == y,
        (Op::GroupRef(x), Op::GroupRef(y)) => x == y,
        (Op::Any, Op::Any) | (Op::Failure, Op::Failure) => true,
        (Op::In(x), Op::In(y)) => x == y,
        _ => false,
    }
}

fn uniq(items: Vec<SetItem>) -> Vec<SetItem> {
    let mut out: Vec<SetItem> = Vec::with_capacity(items.len());
    for i in items {
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

pub(crate) struct State {
    pub flags: u32,
    /// Group names in the order they were defined.
    pub groupdict: Vec<(String, usize)>,
    pub groupwidths: Vec<Option<(u128, u128)>>,
    lookbehindgroups: Option<usize>,
    grouprefpos: Vec<(u64, usize)>,
    frames: usize,
}

impl State {
    pub(crate) fn groups(&self) -> usize {
        self.groupwidths.len()
    }

    pub(crate) fn group_named(&self, name: &str) -> Option<usize> {
        self.groupdict.iter().find(|(n, _)| n == name).map(|&(_, g)| g)
    }

    fn opengroup(&mut self, name: Option<&str>) -> Result<usize, String> {
        let gid = self.groups();
        self.groupwidths.push(None);
        if self.groups() as u64 > MAXGROUPS {
            return Err("too many groups".into());
        }
        if let Some(name) = name {
            if let Some(ogid) = self.group_named(name) {
                return Err(format!("redefinition of group name {} as group {gid}; was group {ogid}", py_repr(name)));
            }
            self.groupdict.push((name.to_string(), gid));
        }
        Ok(gid)
    }

    fn closegroup(&mut self, gid: usize, p: &[Op]) {
        self.groupwidths[gid] = Some(getwidth(p, self));
    }

    fn checkgroup(&self, gid: usize) -> bool {
        gid < self.groups() && self.groupwidths[gid].is_some()
    }

    fn checklookbehindgroup(&self, gid: usize, source: &Tokenizer) -> R<()> {
        if let Some(lb) = self.lookbehindgroups {
            if !self.checkgroup(gid) {
                return Err(source.error("cannot refer to an open group", 0));
            }
            if gid >= lb {
                return Err(source.error("cannot refer to group defined in the same lookbehind subpattern", 0));
            }
        }
        Ok(())
    }

    /// One more Python frame (_parse_sub or _parse).
    fn enter(&mut self) -> R<()> {
        self.frames += 1;
        self.need(0)
    }

    /// RecursionError if `extra` frames more (the tokenizer calls a frame
    /// makes: get + __next is 2) would pass CPython's limit.
    fn need(&self, extra: usize) -> R<()> {
        if BASE_FRAMES + self.frames + extra > RECURSION_LIMIT {
            return Err(Error::bare("maximum recursion depth exceeded"));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.frames -= 1;
    }
}

/// SubPattern.getwidth(): (min, max) characters.
pub(crate) fn getwidth(p: &[Op], state: &State) -> (u128, u128) {
    let (mut lo, mut hi): (u128, u128) = (0, 0);
    for op in p {
        match op {
            Op::Branch(items) => {
                let mut i = MAXWIDTH;
                let mut j = 0;
                for av in items {
                    let (l, h) = getwidth(av, state);
                    i = i.min(l);
                    j = j.max(h);
                }
                lo = lo.saturating_add(i);
                hi = hi.saturating_add(j);
            }
            Op::Atomic(p) | Op::Subpattern { p, .. } => {
                let (i, j) = getwidth(p, state);
                lo = lo.saturating_add(i);
                hi = hi.saturating_add(j);
            }
            Op::Repeat { min, max, item, .. } => {
                let (i, j) = getwidth(item, state);
                lo = lo.saturating_add(i.saturating_mul(*min as u128));
                if *max == MAXREPEAT && j != 0 {
                    hi = MAXWIDTH;
                } else {
                    hi = hi.saturating_add(j.saturating_mul(*max as u128));
                }
            }
            Op::Any | Op::In(_) | Op::Literal(_) | Op::NotLiteral(_) => {
                lo = lo.saturating_add(1);
                hi = hi.saturating_add(1);
            }
            Op::GroupRef(g) => {
                let (i, j) = state.groupwidths[*g].unwrap_or((0, 0));
                lo = lo.saturating_add(i);
                hi = hi.saturating_add(j);
            }
            Op::GroupRefExists { yes, no, .. } => {
                let (mut i, mut j) = getwidth(yes, state);
                if let Some(no) = no {
                    let (l, h) = getwidth(no, state);
                    i = i.min(l);
                    j = j.max(h);
                } else {
                    i = 0;
                }
                lo = lo.saturating_add(i);
                hi = hi.saturating_add(j);
            }
            Op::At(_) | Op::Assert { .. } | Op::Failure => {}
        }
    }
    (lo.min(MAXWIDTH), hi.min(MAXWIDTH))
}

// ── Escapes ──────────────────────────────────────────────────────────────────

const HEXDIGITS: &str = "0123456789abcdefABCDEF";
pub(crate) const OCTDIGITS: &str = "01234567";
pub(crate) const DIGITS: &str = "0123456789";

pub(crate) fn simple_escape(c: char) -> Option<u32> {
    Some(match c {
        'a' => 7,
        'b' => 8,
        'f' => 12,
        'n' => 10,
        'r' => 13,
        't' => 9,
        'v' => 11,
        '\\' => 92,
        _ => return None,
    })
}

fn category_escape(c: char) -> Option<Op> {
    Some(match c {
        'A' => Op::At(AT_BEGINNING_STRING),
        'b' => Op::At(AT_BOUNDARY),
        'B' => Op::At(AT_NON_BOUNDARY),
        'd' => Op::In(vec![SetItem::Category(CATEGORY_DIGIT)]),
        'D' => Op::In(vec![SetItem::Category(CATEGORY_NOT_DIGIT)]),
        's' => Op::In(vec![SetItem::Category(CATEGORY_SPACE)]),
        'S' => Op::In(vec![SetItem::Category(CATEGORY_NOT_SPACE)]),
        'w' => Op::In(vec![SetItem::Category(CATEGORY_WORD)]),
        'W' => Op::In(vec![SetItem::Category(CATEGORY_NOT_WORD)]),
        'Z' => Op::At(AT_END_STRING),
        _ => return None,
    })
}

/// The escapes both kinds share: \x \u \U \N. None when `c` is none of them.
fn hex_or_named(source: &mut Tokenizer, c: char) -> R<Option<u32>> {
    let digits = match c {
        'x' => 2,
        'u' => 4,
        'U' => 8,
        'N' => {
            if !source.matches('{')? {
                return Err(source.error("missing {", 0));
            }
            let charname = source.getuntil('}', "character name")?;
            return match super::unicode::lookup_character(&charname) {
                Some(ch) => Ok(Some(ch as u32)),
                None => Err(source.error(
                    &format!("undefined character name {}", py_repr(&charname)),
                    charname.chars().count() + 4,
                )),
            };
        }
        _ => return Ok(None),
    };
    let more = source.getwhile(digits, HEXDIGITS)?;
    let escape = format!("\\{c}{more}");
    if more.len() != digits {
        return Err(source.error(&format!("incomplete escape {escape}"), escape.len()));
    }
    let v = u32::from_str_radix(&more, 16).unwrap_or(u32::MAX);
    if c == 'U' && v > 0x10ffff {
        // chr() raises ValueError, which ends as "bad escape".
        return Err(source.error(&format!("bad escape {escape}"), escape.len()));
    }
    Ok(Some(v))
}

enum ClassCode {
    Literal(u32),
    Category(u32),
}

fn class_escape(source: &mut Tokenizer, escape: Tok) -> R<ClassCode> {
    let c = escape.esc().expect("an escape");
    if let Some(v) = simple_escape(c) {
        return Ok(ClassCode::Literal(v));
    }
    if let Some(Op::In(items)) = category_escape(c) {
        if let SetItem::Category(cat) = items[0] {
            return Ok(ClassCode::Category(cat));
        }
    }
    if let Some(v) = hex_or_named(source, c)? {
        return Ok(ClassCode::Literal(v));
    }
    if OCTDIGITS.contains(c) {
        let more = source.getwhile(2, OCTDIGITS)?;
        let escape = format!("\\{c}{more}");
        let v = u32::from_str_radix(&escape[1..], 8).unwrap_or(0);
        if v > 0o377 {
            return Err(source.error(&format!("octal escape value {escape} outside of range 0-0o377"), escape.len()));
        }
        return Ok(ClassCode::Literal(v));
    }
    if !DIGITS.contains(c) && !c.is_ascii_alphabetic() {
        return Ok(ClassCode::Literal(c as u32));
    }
    Err(source.error(&format!("bad escape {escape}"), 2))
}

fn escape(source: &mut Tokenizer, escape: Tok, state: &State) -> R<Op> {
    let c = escape.esc().expect("an escape");
    if let Some(op) = category_escape(c) {
        return Ok(op);
    }
    if let Some(v) = simple_escape(c) {
        return Ok(Op::Literal(v));
    }
    if let Some(v) = hex_or_named(source, c)? {
        return Ok(Op::Literal(v));
    }
    if c == '0' {
        let more = source.getwhile(2, OCTDIGITS)?;
        return Ok(Op::Literal(u32::from_str_radix(&format!("0{more}"), 8).unwrap_or(0)));
    }
    if DIGITS.contains(c) {
        let mut esc = format!("\\{c}");
        if source.next_in(DIGITS) {
            let d = source.get()?.and_then(Tok::plain).expect("a digit");
            esc.push(d);
            if OCTDIGITS.contains(c) && OCTDIGITS.contains(d) && source.next_in(OCTDIGITS) {
                let e = source.get()?.and_then(Tok::plain).expect("a digit");
                esc.push(e);
                let v = u32::from_str_radix(&esc[1..], 8).unwrap_or(0);
                if v > 0o377 {
                    return Err(source.error(&format!("octal escape value {esc} outside of range 0-0o377"), esc.len()));
                }
                return Ok(Op::Literal(v));
            }
        }
        let group: usize = esc[1..].parse().unwrap_or(0);
        if group < state.groups() {
            if !state.checkgroup(group) {
                return Err(source.error("cannot refer to an open group", esc.len()));
            }
            state.checklookbehindgroup(group, source)?;
            return Ok(Op::GroupRef(group));
        }
        return Err(source.error(&format!("invalid group reference {group}"), esc.len() - 1));
    }
    if !c.is_ascii_alphabetic() {
        return Ok(Op::Literal(c as u32));
    }
    Err(source.error(&format!("bad escape {escape}"), 2))
}

// ── The parser ───────────────────────────────────────────────────────────────

fn parse_sub(source: &mut Tokenizer, state: &mut State, verbose: bool, nested: usize) -> R<Vec<Op>> {
    state.enter()?;
    let mut items: Vec<Vec<Op>> = Vec::new();
    let mut verbose = verbose;
    loop {
        let first = nested == 0 && items.is_empty();
        items.push(parse(source, state, verbose, nested + 1, first)?);
        if !source.matches('|')? {
            break;
        }
        if nested == 0 {
            verbose = state.flags & SRE_FLAG_VERBOSE != 0;
        }
    }
    state.leave();

    if items.len() == 1 {
        return Ok(items.pop().expect("one item"));
    }

    let mut subpattern = Vec::new();
    // Move a prefix all alternatives share out of the branch.
    loop {
        let mut prefix: Option<&Op> = None;
        let mut all = true;
        for item in &items {
            let Some(first) = item.first() else {
                all = false;
                break;
            };
            match prefix {
                None => prefix = Some(first),
                Some(p) if !same(first, p) => {
                    all = false;
                    break;
                }
                Some(_) => {}
            }
        }
        if !all {
            break;
        }
        let p = items[0][0].clone();
        for item in &mut items {
            item.remove(0);
        }
        subpattern.push(p);
    }

    // A branch of single characters and sets becomes one set.
    let mut set = Vec::new();
    let mut ok = true;
    for item in &items {
        if item.len() != 1 {
            ok = false;
            break;
        }
        match &item[0] {
            Op::Literal(c) => set.push(SetItem::Literal(*c)),
            Op::In(av) if av.first() != Some(&SetItem::Negate) => set.extend(av.iter().cloned()),
            _ => {
                ok = false;
                break;
            }
        }
    }
    if ok {
        subpattern.push(Op::In(uniq(set)));
        return Ok(subpattern);
    }
    subpattern.push(Op::Branch(items));
    Ok(subpattern)
}

fn parse(source: &mut Tokenizer, state: &mut State, verbose: bool, nested: usize, first: bool) -> R<Vec<Op>> {
    state.enter()?;
    // SubPattern.__init__, or get + __next for a first token.
    state.need(if source.next.is_some_and(|t| !t.is('|') && !t.is(')')) { 2 } else { 1 })?;
    let mut sp: Vec<Op> = Vec::new();
    let mut verbose = verbose;

    while let Some(this) = source.next {
        if this.is('|') || this.is(')') {
            break;
        }
        source.get()?;

        if verbose {
            if this.in_str(WHITESPACE) {
                continue;
            }
            if this.is('#') {
                loop {
                    match source.get()? {
                        None => break,
                        Some(t) if t.is('\n') => break,
                        _ => {}
                    }
                }
                continue;
            }
        }

        if let Some(e) = this.esc() {
            if "xuUN0123456789".contains(e) {
                // _escape, then getwhile / get / match, then __next.
                state.need(3)?;
            }
            let code = escape(source, this, state)?;
            sp.push(code);
            continue;
        }
        let ch = this.0;
        if !SPECIAL_CHARS.contains(ch) {
            sp.push(Op::Literal(ch as u32));
        } else if ch == '[' {
            let here = source.tell() - 1;
            let mut set: Vec<SetItem> = Vec::new();
            let negate = source.matches('^')?;
            loop {
                let Some(this) = source.get()? else {
                    return Err(source.error("unterminated character set", source.tell() - here));
                };
                if this.is(']') && !set.is_empty() {
                    break;
                }
                if this.esc().is_some_and(|e| "xuUN01234567".contains(e)) {
                    state.need(3)?;
                }
                let code1 = if this.esc().is_some() { class_escape(source, this)? } else { ClassCode::Literal(this.0 as u32) };
                if source.matches('-')? {
                    let Some(that) = source.get()? else {
                        return Err(source.error("unterminated character set", source.tell() - here));
                    };
                    if that.is(']') {
                        set.push(match code1 {
                            ClassCode::Literal(c) => SetItem::Literal(c),
                            ClassCode::Category(c) => SetItem::Category(c),
                        });
                        set.push(SetItem::Literal('-' as u32));
                        break;
                    }
                    let code2 = if that.esc().is_some() { class_escape(source, that)? } else { ClassCode::Literal(that.0 as u32) };
                    let bad = || {
                        let msg = format!("bad character range {this}-{that}");
                        source.error(&msg, this.len() + 1 + that.len())
                    };
                    let (ClassCode::Literal(lo), ClassCode::Literal(hi)) = (code1, code2) else {
                        return Err(bad());
                    };
                    if hi < lo {
                        return Err(bad());
                    }
                    set.push(SetItem::Range(lo, hi));
                } else {
                    set.push(match code1 {
                        ClassCode::Literal(c) => SetItem::Literal(c),
                        ClassCode::Category(c) => SetItem::Category(c),
                    });
                }
            }
            let mut set = uniq(set);
            if set.len() == 1 {
                if let SetItem::Literal(c) = set[0] {
                    sp.push(if negate { Op::NotLiteral(c) } else { Op::Literal(c) });
                    continue;
                }
            }
            if negate {
                set.insert(0, SetItem::Negate);
            }
            sp.push(Op::In(set));
        } else if REPEAT_CHARS.contains(ch) {
            let here = source.tell();
            let (min, max) = match ch {
                '?' => (0, 1),
                '*' => (0, MAXREPEAT),
                '+' => (1, MAXREPEAT),
                _ => {
                    if source.next.is_some_and(|t| t.is('}')) {
                        sp.push(Op::Literal('{' as u32));
                        continue;
                    }
                    let (mut min, mut max) = (0, MAXREPEAT);
                    let mut lo = String::new();
                    let mut hi = String::new();
                    while source.next_in(DIGITS) {
                        lo.push(source.get()?.expect("a digit").0);
                    }
                    if source.matches(',')? {
                        while source.next_in(DIGITS) {
                            hi.push(source.get()?.expect("a digit").0);
                        }
                    } else {
                        hi = lo.clone();
                    }
                    if !source.matches('}')? {
                        sp.push(Op::Literal('{' as u32));
                        source.seek(here)?;
                        continue;
                    }
                    let too_large = || Error::bare("the repetition number is too large");
                    if !lo.is_empty() {
                        min = int_of(&lo).1.unwrap_or(u64::MAX);
                        if min >= MAXREPEAT {
                            return Err(too_large());
                        }
                    }
                    if !hi.is_empty() {
                        max = int_of(&hi).1.unwrap_or(u64::MAX);
                        if max >= MAXREPEAT {
                            return Err(too_large());
                        }
                        if max < min {
                            return Err(source.error("min repeat greater than max repeat", source.tell() - here));
                        }
                    }
                    (min, max)
                }
            };
            let at = source.tell() - here + 1;
            match sp.last() {
                None | Some(Op::At(_)) => return Err(source.error("nothing to repeat", at)),
                Some(Op::Repeat { .. }) => return Err(source.error("multiple repeat", at)),
                _ => {}
            }
            let last = sp.pop().expect("an item");
            let item = match last {
                Op::Subpattern { group: None, add: 0, del: 0, p } => p,
                other => vec![other],
            };
            let kind = if source.matches('?')? {
                RepeatKind::Min
            } else if source.matches('+')? {
                RepeatKind::Possessive
            } else {
                RepeatKind::Max
            };
            sp.push(Op::Repeat { kind, min, max, item });
        } else if ch == '.' {
            sp.push(Op::Any);
        } else if ch == '(' {
            let start = source.tell() - 1;
            let mut capture = true;
            let mut atomic = false;
            let mut name: Option<String> = None;
            let (mut add_flags, mut del_flags) = (0, 0);
            if source.matches('?')? {
                let Some(c) = source.get()? else {
                    return Err(source.error("unexpected end of pattern", 0));
                };
                if c.is('P') {
                    if source.matches('<')? {
                        let n = source.getuntil('>', "group name")?;
                        source.checkgroupname(&n, 1)?;
                        name = Some(n);
                    } else if source.matches('=')? {
                        let n = source.getuntil(')', "group name")?;
                        source.checkgroupname(&n, 1)?;
                        let nlen = n.chars().count();
                        let Some(gid) = state.group_named(&n) else {
                            return Err(source.error(&format!("unknown group name {}", py_repr(&n)), nlen + 1));
                        };
                        if !state.checkgroup(gid) {
                            return Err(source.error("cannot refer to an open group", nlen + 1));
                        }
                        state.checklookbehindgroup(gid, source)?;
                        sp.push(Op::GroupRef(gid));
                        continue;
                    } else {
                        let Some(c) = source.get()? else {
                            return Err(source.error("unexpected end of pattern", 0));
                        };
                        return Err(source.error(&format!("unknown extension ?P{c}"), c.len() + 2));
                    }
                } else if c.is(':') {
                    capture = false;
                } else if c.is('#') {
                    loop {
                        if source.next.is_none() {
                            return Err(source.error("missing ), unterminated comment", source.tell() - start));
                        }
                        if source.get()?.is_some_and(|t| t.is(')')) {
                            break;
                        }
                    }
                    continue;
                } else if c.in_str("=!<") {
                    let mut kind = c;
                    let mut behind = false;
                    let mut saved: Option<usize> = None;
                    if c.is('<') {
                        let Some(k) = source.get()? else {
                            return Err(source.error("unexpected end of pattern", 0));
                        };
                        if !k.in_str("=!") {
                            return Err(source.error(&format!("unknown extension ?<{k}"), k.len() + 2));
                        }
                        kind = k;
                        behind = true;
                        saved = state.lookbehindgroups;
                        if saved.is_none() {
                            state.lookbehindgroups = Some(state.groups());
                        }
                    }
                    let p = parse_sub(source, state, verbose, nested + 1)?;
                    if behind && saved.is_none() {
                        state.lookbehindgroups = None;
                    }
                    if !source.matches(')')? {
                        return Err(source.error("missing ), unterminated subpattern", source.tell() - start));
                    }
                    if kind.is('=') {
                        sp.push(Op::Assert { neg: false, behind, p });
                    } else if !p.is_empty() {
                        sp.push(Op::Assert { neg: true, behind, p });
                    } else {
                        sp.push(Op::Failure);
                    }
                    continue;
                } else if c.is('(') {
                    let condname = source.getuntil(')', "group name")?;
                    let clen = condname.chars().count();
                    let condgroup;
                    if !is_ascii_decimal(&condname) {
                        source.checkgroupname(&condname, 1)?;
                        match state.group_named(&condname) {
                            Some(g) => condgroup = g,
                            None => {
                                return Err(source.error(&format!("unknown group name {}", py_repr(&condname)), clen + 1));
                            }
                        }
                    } else {
                        let (spelled, value) = int_of(&condname);
                        let v = value.unwrap_or(u64::MAX);
                        if v == 0 {
                            return Err(source.error("bad group number", clen + 1));
                        }
                        if v >= MAXGROUPS {
                            return Err(source.error(&format!("invalid group reference {spelled}"), clen + 1));
                        }
                        if !state.grouprefpos.iter().any(|&(g, _)| g == v) {
                            let at = source.tell() - clen - 1;
                            state.grouprefpos.push((v, at));
                        }
                        condgroup = v as usize;
                    }
                    state.checklookbehindgroup(condgroup, source)?;
                    let item_yes = parse(source, state, verbose, nested + 1, false)?;
                    let item_no = if source.matches('|')? {
                        let no = parse(source, state, verbose, nested + 1, false)?;
                        if source.next.is_some_and(|t| t.is('|')) {
                            return Err(source.error("conditional backref with more than two branches", 0));
                        }
                        Some(no)
                    } else {
                        None
                    };
                    if !source.matches(')')? {
                        return Err(source.error("missing ), unterminated subpattern", source.tell() - start));
                    }
                    sp.push(Op::GroupRefExists { group: condgroup, yes: item_yes, no: item_no });
                    continue;
                } else if c.is('>') {
                    capture = false;
                    atomic = true;
                } else if c.plain().is_some_and(|ch| flag_of(ch).is_some()) || c.is('-') {
                    match parse_flags(source, state, c)? {
                        None => {
                            if !first || !sp.is_empty() {
                                return Err(source.error(
                                    "global flags not at the start of the expression",
                                    source.tell() - start,
                                ));
                            }
                            verbose = state.flags & SRE_FLAG_VERBOSE != 0;
                            continue;
                        }
                        Some((a, d)) => {
                            add_flags = a;
                            del_flags = d;
                            capture = false;
                        }
                    }
                } else {
                    return Err(source.error(&format!("unknown extension ?{c}"), c.len() + 1));
                }
            }

            let group = if capture {
                match state.opengroup(name.as_deref()) {
                    Ok(g) => Some(g),
                    Err(msg) => {
                        let off = name.as_deref().map_or(0, |n| n.chars().count()) + 1;
                        return Err(source.error(&msg, off));
                    }
                }
            } else {
                None
            };
            let sub_verbose = (verbose || add_flags & SRE_FLAG_VERBOSE != 0) && del_flags & SRE_FLAG_VERBOSE == 0;
            let p = parse_sub(source, state, sub_verbose, nested + 1)?;
            if !source.matches(')')? {
                return Err(source.error("missing ), unterminated subpattern", source.tell() - start));
            }
            if let Some(g) = group {
                state.closegroup(g, &p);
            }
            if atomic {
                sp.push(Op::Atomic(p));
            } else {
                sp.push(Op::Subpattern { group, add: add_flags, del: del_flags, p });
            }
        } else if ch == '^' {
            sp.push(Op::At(AT_BEGINNING));
        } else if ch == '$' {
            sp.push(Op::At(AT_END));
        }
    }

    // Unpack non-capturing groups without flags.
    let mut i = sp.len();
    while i > 0 {
        i -= 1;
        if matches!(sp[i], Op::Subpattern { group: None, add: 0, del: 0, .. }) {
            if let Op::Subpattern { p, .. } = sp.remove(i) {
                sp.splice(i..i, p);
            }
        }
    }
    state.leave();
    Ok(sp)
}

fn flag_of(c: char) -> Option<u32> {
    Some(match c {
        'i' => SRE_FLAG_IGNORECASE,
        'L' => SRE_FLAG_LOCALE,
        'm' => SRE_FLAG_MULTILINE,
        's' => SRE_FLAG_DOTALL,
        'x' => SRE_FLAG_VERBOSE,
        'a' => SRE_FLAG_ASCII,
        'u' => SRE_FLAG_UNICODE,
        _ => return None,
    })
}

fn tok_flag(t: Tok) -> Option<u32> {
    t.plain().and_then(flag_of)
}

fn tok_isalpha(t: Tok) -> bool {
    t.plain().is_some_and(is_alpha)
}

/// None for global flags `(?…)`, else the flags a `(?…:` group turns on and off.
fn parse_flags(source: &mut Tokenizer, state: &mut State, c: Tok) -> R<Option<(u32, u32)>> {
    let mut add_flags = 0;
    let mut del_flags = 0;
    let mut c = c;
    if !c.is('-') {
        loop {
            let flag = tok_flag(c).expect("a flag");
            if c.is('L') {
                return Err(source.error("bad inline flags: cannot use 'L' flag with a str pattern", 0));
            }
            add_flags |= flag;
            if flag & TYPE_FLAGS != 0 && add_flags & TYPE_FLAGS != flag {
                return Err(source.error("bad inline flags: flags 'a', 'u' and 'L' are incompatible", 0));
            }
            let Some(n) = source.get()? else {
                return Err(source.error("missing -, : or )", 0));
            };
            c = n;
            if c.in_str(")-:") {
                break;
            }
            if tok_flag(c).is_none() {
                let msg = if tok_isalpha(c) { "unknown flag" } else { "missing -, : or )" };
                return Err(source.error(msg, c.len()));
            }
        }
    }
    if c.is(')') {
        state.flags |= add_flags;
        return Ok(None);
    }
    if c.is('-') {
        let Some(n) = source.get()? else {
            return Err(source.error("missing flag", 0));
        };
        c = n;
        if tok_flag(c).is_none() {
            let msg = if tok_isalpha(c) { "unknown flag" } else { "missing flag" };
            return Err(source.error(msg, c.len()));
        }
        loop {
            let flag = tok_flag(c).expect("a flag");
            if flag & TYPE_FLAGS != 0 {
                return Err(source.error("bad inline flags: cannot turn off flags 'a', 'u' and 'L'", 0));
            }
            del_flags |= flag;
            let Some(n) = source.get()? else {
                return Err(source.error("missing :", 0));
            };
            c = n;
            if c.is(':') {
                break;
            }
            if tok_flag(c).is_none() {
                let msg = if tok_isalpha(c) { "unknown flag" } else { "missing :" };
                return Err(source.error(msg, c.len()));
            }
        }
    }
    if add_flags & del_flags != 0 {
        return Err(source.error("bad inline flags: flag turned on and off", 1));
    }
    Ok(Some((add_flags, del_flags)))
}

pub(crate) struct Parsed {
    pub data: Vec<Op>,
    pub state: State,
}

/// _parser.parse(): the parsed pattern, with the global flags (inline ones
/// included, UNICODE added unless ASCII) in `state.flags`.
pub(crate) fn parse_pattern(pattern: &[char], flags: u32) -> R<Parsed> {
    let mut source = Tokenizer::new(pattern)?;
    let mut state = State {
        flags,
        groupdict: Vec::new(),
        groupwidths: vec![None],
        lookbehindgroups: None,
        grouprefpos: Vec::new(),
        frames: 0,
    };
    let data = parse_sub(&mut source, &mut state, flags & SRE_FLAG_VERBOSE != 0, 0)?;

    // fix_flags
    if state.flags & SRE_FLAG_LOCALE != 0 {
        return Err(Error::bare("cannot use LOCALE flag with a str pattern"));
    }
    if state.flags & SRE_FLAG_ASCII == 0 {
        state.flags |= SRE_FLAG_UNICODE;
    } else if state.flags & SRE_FLAG_UNICODE != 0 {
        return Err(Error::bare("ASCII and UNICODE flags are incompatible"));
    }

    if source.next.is_some() {
        return Err(source.error("unbalanced parenthesis", 0));
    }
    for &(g, pos) in &state.grouprefpos {
        if g >= state.groups() as u64 {
            return Err(Error::at(&format!("invalid group reference {g}"), pattern, pos));
        }
    }
    Ok(Parsed { data, state })
}
