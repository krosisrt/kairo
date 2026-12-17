//! Lib/re/_compiler.py (CPython 3.13): the parsed pattern to the code the
//! _sre matcher runs, with the INFO block (widths, literal prefix or first
//! character set) and the charset optimisations (CHARSET bitmaps,
//! BIGCHARSET, case folding with _casefix's extra cases).

use super::casefix::extra_cases;
use super::constants::*;
use super::parser::{getwidth, Error, Op, Parsed, RepeatKind, SetItem, State};
use super::sre::string::lower_ascii;

/// How IGNORECASE folds: `_sre.unicode_*` or `_sre.ascii_*`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fold {
    Ascii,
    Unicode,
}

/// CPython's _PyUnicode_ToLowercase / _PyUnicode_ToUppercase: the simple
/// mapping, or for a character with a special (multi-character) mapping its
/// first character. So `ß`, whose uppercase is "SS", is cased. Lowercase
/// agrees with the matcher's `lower_unicode` for every character.
fn py_lower(ch: u32) -> u32 {
    char::from_u32(ch).and_then(|c| c.to_lowercase().next()).map_or(ch, |c| c as u32)
}

fn py_upper(ch: u32) -> u32 {
    char::from_u32(ch).and_then(|c| c.to_uppercase().next()).map_or(ch, |c| c as u32)
}

impl Fold {
    fn iscased(self, ch: u32) -> bool {
        match self {
            Fold::Ascii => ch < 128 && (ch as u8).is_ascii_alphabetic(),
            Fold::Unicode => ch != py_lower(ch) || ch != py_upper(ch),
        }
    }
    fn lower(self, ch: u32) -> u32 {
        match self {
            Fold::Ascii => lower_ascii(ch),
            Fold::Unicode => py_lower(ch),
        }
    }
    /// _casefix's extra cases (Unicode only).
    fn fixes(self, lo: u32) -> &'static [u32] {
        match self {
            Fold::Ascii => &[],
            Fold::Unicode => extra_cases(lo),
        }
    }
}

/// The fold IGNORECASE uses under these flags, if it is on.
fn fold_for(flags: u32) -> Option<Fold> {
    if flags & SRE_FLAG_IGNORECASE == 0 || flags & SRE_FLAG_LOCALE != 0 {
        return None;
    }
    Some(if flags & SRE_FLAG_UNICODE != 0 { Fold::Unicode } else { Fold::Ascii })
}

/// _get_iscased(): the predicate the prefix search uses.
fn iscased_for(flags: u32) -> Option<Fold> {
    if flags & SRE_FLAG_IGNORECASE == 0 {
        return None;
    }
    Some(if flags & SRE_FLAG_UNICODE != 0 { Fold::Unicode } else { Fold::Ascii })
}

fn combine_flags(flags: u32, add: u32, del: u32) -> u32 {
    let flags = if add & TYPE_FLAGS != 0 { flags & !TYPE_FLAGS } else { flags };
    (flags | add) & !del
}

struct Ctx<'a> {
    state: &'a State,
}

fn compile_ops(code: &mut Vec<u32>, pattern: &[Op], flags: u32, cx: &Ctx) -> Result<(), Error> {
    let fold = fold_for(flags);
    for op in pattern {
        match op {
            Op::Literal(av) | Op::NotLiteral(av) => {
                let not = matches!(op, Op::NotLiteral(_));
                let plain = if not { NOT_LITERAL } else { LITERAL };
                match fold {
                    Some(f) if f.iscased(*av) => {
                        let lo = f.lower(*av);
                        let fixes = f.fixes(lo);
                        if f == Fold::Ascii {
                            code.extend([if not { NOT_LITERAL_IGNORE } else { LITERAL_IGNORE }, lo]);
                        } else if fixes.is_empty() {
                            code.extend([if not { NOT_LITERAL_UNI_IGNORE } else { LITERAL_UNI_IGNORE }, lo]);
                        } else {
                            code.push(IN_UNI_IGNORE);
                            let skip = code.len();
                            code.push(0);
                            if not {
                                code.push(NEGATE);
                            }
                            for &k in std::iter::once(&lo).chain(fixes) {
                                code.extend([LITERAL, k]);
                            }
                            code.push(FAILURE);
                            code[skip] = (code.len() - skip) as u32;
                        }
                    }
                    _ => code.extend([plain, *av]),
                }
            }
            Op::In(av) => {
                let (charset, hascased) = optimize_charset(av, fold);
                code.push(if !hascased {
                    IN
                } else if fold == Some(Fold::Ascii) {
                    IN_IGNORE
                } else {
                    IN_UNI_IGNORE
                });
                let skip = code.len();
                code.push(0);
                compile_charset(&charset, flags, code);
                code[skip] = (code.len() - skip) as u32;
            }
            Op::Any => code.push(if flags & SRE_FLAG_DOTALL != 0 { ANY_ALL } else { ANY }),
            Op::Repeat { kind, min, max, item } => {
                let (repeat, until, one) = match kind {
                    RepeatKind::Min => (REPEAT, MIN_UNTIL, MIN_REPEAT_ONE),
                    RepeatKind::Max => (REPEAT, MAX_UNTIL, REPEAT_ONE),
                    RepeatKind::Possessive => (POSSESSIVE_REPEAT, SUCCESS, POSSESSIVE_REPEAT_ONE),
                };
                if simple(item) {
                    code.push(one);
                    let skip = code.len();
                    code.extend([0, *min as u32, *max as u32]);
                    compile_ops(code, item, flags, cx)?;
                    code.push(SUCCESS);
                    code[skip] = (code.len() - skip) as u32;
                } else {
                    code.push(repeat);
                    let skip = code.len();
                    code.extend([0, *min as u32, *max as u32]);
                    compile_ops(code, item, flags, cx)?;
                    code[skip] = (code.len() - skip) as u32;
                    code.push(until);
                }
            }
            Op::Subpattern { group, add, del, p } => {
                if let Some(g) = group {
                    code.extend([MARK, ((g - 1) * 2) as u32]);
                }
                compile_ops(code, p, combine_flags(flags, *add, *del), cx)?;
                if let Some(g) = group {
                    code.extend([MARK, ((g - 1) * 2 + 1) as u32]);
                }
            }
            Op::Atomic(p) => {
                code.push(ATOMIC_GROUP);
                let skip = code.len();
                code.push(0);
                compile_ops(code, p, flags, cx)?;
                code.push(SUCCESS);
                code[skip] = (code.len() - skip) as u32;
            }
            Op::Failure => code.push(FAILURE),
            Op::Assert { neg, behind, p } => {
                code.push(if *neg { ASSERT_NOT } else { ASSERT });
                let skip = code.len();
                code.push(0);
                if !*behind {
                    code.push(0);
                } else {
                    let (lo, hi) = getwidth(p, cx.state);
                    if lo > MAXCODE as u128 {
                        return Err(Error::bare("looks too much behind"));
                    }
                    if lo != hi {
                        return Err(Error::bare("look-behind requires fixed-width pattern"));
                    }
                    code.push(lo as u32);
                }
                compile_ops(code, p, flags, cx)?;
                code.push(SUCCESS);
                code[skip] = (code.len() - skip) as u32;
            }
            Op::At(av) => {
                let mut av = *av;
                if flags & SRE_FLAG_MULTILINE != 0 {
                    av = match av {
                        AT_BEGINNING => AT_BEGINNING_LINE,
                        AT_END => AT_END_LINE,
                        x => x,
                    };
                }
                if flags & SRE_FLAG_UNICODE != 0 {
                    av = match av {
                        AT_BOUNDARY => AT_UNI_BOUNDARY,
                        AT_NON_BOUNDARY => AT_UNI_NON_BOUNDARY,
                        x => x,
                    };
                }
                code.extend([AT, av]);
            }
            Op::Branch(items) => {
                code.push(BRANCH);
                let mut tails = Vec::new();
                for av in items {
                    let skip = code.len();
                    code.push(0);
                    compile_ops(code, av, flags, cx)?;
                    code.push(JUMP);
                    tails.push(code.len());
                    code.push(0);
                    code[skip] = (code.len() - skip) as u32;
                }
                code.push(FAILURE);
                for t in tails {
                    code[t] = (code.len() - t) as u32;
                }
            }
            Op::GroupRef(g) => {
                code.push(match fold {
                    None => GROUPREF,
                    Some(Fold::Ascii) => GROUPREF_IGNORE,
                    Some(Fold::Unicode) => GROUPREF_UNI_IGNORE,
                });
                code.push((g - 1) as u32);
            }
            Op::GroupRefExists { group, yes, no } => {
                code.extend([GROUPREF_EXISTS, (group - 1) as u32]);
                let skipyes = code.len();
                code.push(0);
                compile_ops(code, yes, flags, cx)?;
                match no {
                    Some(no) if !no.is_empty() => {
                        code.push(JUMP);
                        let skipno = code.len();
                        code.push(0);
                        code[skipyes] = (code.len() - skipyes + 1) as u32;
                        compile_ops(code, no, flags, cx)?;
                        code[skipno] = (code.len() - skipno) as u32;
                    }
                    _ => code[skipyes] = (code.len() - skipyes + 1) as u32,
                }
            }
        }
    }
    Ok(())
}

fn compile_charset(charset: &[SetItem], flags: u32, code: &mut Vec<u32>) {
    for item in charset {
        match item {
            SetItem::Negate => code.push(NEGATE),
            SetItem::Literal(c) => code.extend([LITERAL, *c]),
            SetItem::Range(a, b) => code.extend([RANGE, *a, *b]),
            SetItem::RangeUniIgnore(a, b) => code.extend([RANGE_UNI_IGNORE, *a, *b]),
            SetItem::Charset(words) => {
                code.push(CHARSET);
                code.extend(words);
            }
            SetItem::BigCharset(words) => {
                code.push(BIGCHARSET);
                code.extend(words);
            }
            SetItem::Category(c) => {
                code.push(CATEGORY);
                code.push(if flags & SRE_FLAG_UNICODE != 0 { c + CH_UNICODE_OFFSET } else { *c });
            }
        }
    }
    code.push(FAILURE);
}

/// Mark `i` in the character map; Err where Python's bytearray raises IndexError.
fn mark(charmap: &mut [u8], i: u32) -> Result<(), ()> {
    match charmap.get_mut(i as usize) {
        Some(b) => {
            *b = 1;
            Ok(())
        }
        None => Err(()),
    }
}

/// _optimize_charset(): the set, rewritten, and whether case matters in it.
fn optimize_charset(charset: &[SetItem], fold: Option<Fold>) -> (Vec<SetItem>, bool) {
    let mut out: Vec<SetItem> = Vec::new();
    let mut tail: Vec<SetItem> = Vec::new();
    let mut charmap = vec![0u8; 256];
    let mut hascased = false;
    for item in charset {
        match *item {
            SetItem::Literal(c) => {
                let mut av = c;
                loop {
                    let res: Result<(), ()> = (|| {
                        if let Some(f) = fold {
                            av = f.lower(av);
                            mark(&mut charmap, av)?;
                            for &k in f.fixes(av) {
                                mark(&mut charmap, k)?;
                            }
                            if !hascased && f.iscased(av) {
                                hascased = true;
                            }
                            Ok(())
                        } else {
                            mark(&mut charmap, av)
                        }
                    })();
                    if res.is_ok() {
                        break;
                    }
                    if charmap.len() == 256 {
                        charmap.resize(65536, 0);
                        continue;
                    }
                    if let Some(f) = fold {
                        if !hascased && f.iscased(av) {
                            hascased = true;
                        }
                    }
                    tail.push(SetItem::Literal(av));
                    break;
                }
            }
            SetItem::Range(lo, hi) => loop {
                let res: Result<(), ()> = (|| {
                    if let Some(f) = fold {
                        for i in lo..=hi {
                            let l = f.lower(i);
                            mark(&mut charmap, l)?;
                            for &k in f.fixes(l) {
                                mark(&mut charmap, k)?;
                            }
                        }
                        if !hascased {
                            hascased = (lo..=hi).any(|i| f.iscased(i));
                        }
                        Ok(())
                    } else {
                        for i in lo..=hi {
                            mark(&mut charmap, i)?;
                        }
                        Ok(())
                    }
                })();
                if res.is_ok() {
                    break;
                }
                if charmap.len() == 256 {
                    charmap.resize(65536, 0);
                    continue;
                }
                let mut it = SetItem::Range(lo, hi);
                if let Some(f) = fold {
                    if f == Fold::Unicode {
                        it = SetItem::RangeUniIgnore(lo, hi);
                    }
                    hascased = true;
                }
                tail.push(it);
                break;
            },
            SetItem::Negate => out.push(SetItem::Negate),
            ref other => tail.push(other.clone()),
        }
    }

    // Compress the character map.
    let find = |v: u8, from: usize| charmap.iter().skip(from).position(|&b| b == v).map(|i| i + from);
    let mut runs: Option<Vec<(usize, usize)>> = Some(Vec::new());
    let mut q = 0;
    while let Some(p) = find(1, q) {
        let r = runs.as_mut().expect("runs");
        if r.len() >= 2 {
            runs = None;
            break;
        }
        match find(0, p) {
            Some(nq) => {
                q = nq;
                r.push((p, q));
            }
            None => {
                r.push((p, charmap.len()));
                break;
            }
        }
    }
    if let Some(runs) = runs {
        for (p, q) in runs {
            if q - p == 1 {
                out.push(SetItem::Literal(p as u32));
            } else {
                out.push(SetItem::Range(p as u32, (q - 1) as u32));
            }
        }
        out.extend(tail);
        if hascased || out.len() < charset.len() {
            return (out, hascased);
        }
        return (charset.to_vec(), hascased);
    }

    if charmap.len() == 256 {
        out.push(SetItem::Charset(mk_bitmap(&charmap)));
        out.extend(tail);
        return (out, hascased);
    }

    // BIGCHARSET: 256-character chunks, duplicates shared.
    let mut comps: Vec<(&[u8], u8)> = Vec::new();
    let mut mapping = [0u8; 256];
    let mut block = 0usize;
    let mut data: Vec<u8> = Vec::new();
    for i in (0..65536).step_by(256) {
        let chunk = &charmap[i..i + 256];
        if let Some(&(_, b)) = comps.iter().find(|(c, _)| *c == chunk) {
            mapping[i / 256] = b;
        } else {
            mapping[i / 256] = block as u8;
            comps.push((chunk, block as u8));
            block += 1;
            data.extend_from_slice(chunk);
        }
    }
    let mut words = vec![block as u32];
    words.extend(mapping.chunks(4).map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]])));
    words.extend(mk_bitmap(&data));
    out.push(SetItem::BigCharset(words));
    out.extend(tail);
    (out, hascased)
}

fn mk_bitmap(bits: &[u8]) -> Vec<u32> {
    bits.chunks(32)
        .map(|w| w.iter().enumerate().fold(0u32, |acc, (i, &b)| if b != 0 { acc | (1 << i) } else { acc }))
        .collect()
}

fn simple(p: &[Op]) -> bool {
    if p.len() != 1 {
        return false;
    }
    match &p[0] {
        Op::Subpattern { group, p, .. } => group.is_none() && simple(p),
        Op::Literal(_) | Op::NotLiteral(_) | Op::Any | Op::In(_) => true,
        _ => false,
    }
}

fn generate_overlap_table(prefix: &[u32]) -> Vec<u32> {
    let mut table = vec![0u32; prefix.len()];
    for i in 1..prefix.len() {
        let mut idx = table[i - 1] as usize;
        loop {
            if prefix[i] == prefix[idx] {
                table[i] = idx as u32 + 1;
                break;
            }
            if idx == 0 {
                table[i] = 0;
                break;
            }
            idx = table[idx - 1] as usize;
        }
    }
    table
}

/// (prefix, prefix_skip, got_all)
fn get_literal_prefix(pattern: &[Op], flags: u32) -> (Vec<u32>, Option<usize>, bool) {
    let mut prefix = Vec::new();
    let mut prefix_skip: Option<usize> = None;
    let iscased = iscased_for(flags);
    for op in pattern {
        match op {
            Op::Literal(av) => {
                if iscased.is_some_and(|f| f.iscased(*av)) {
                    return (prefix, prefix_skip, false);
                }
                prefix.push(*av);
            }
            Op::Subpattern { group, add, del, p } => {
                let flags1 = combine_flags(flags, *add, *del);
                if flags1 & SRE_FLAG_IGNORECASE != 0 && flags1 & SRE_FLAG_LOCALE != 0 {
                    return (prefix, prefix_skip, false);
                }
                let (prefix1, prefix_skip1, got_all) = get_literal_prefix(p, flags1);
                if prefix_skip.is_none() {
                    if group.is_some() {
                        prefix_skip = Some(prefix.len());
                    } else if let Some(s1) = prefix_skip1 {
                        prefix_skip = Some(prefix.len() + s1);
                    }
                }
                prefix.extend(prefix1);
                if !got_all {
                    return (prefix, prefix_skip, false);
                }
            }
            _ => return (prefix, prefix_skip, false),
        }
    }
    (prefix, prefix_skip, true)
}

fn get_charset_prefix(pattern: &[Op], flags: u32) -> Option<Vec<SetItem>> {
    let mut pattern = pattern;
    let mut flags = flags;
    let op = loop {
        let op = pattern.first()?;
        let Op::Subpattern { add, del, p, .. } = op else { break op };
        flags = combine_flags(flags, *add, *del);
        if flags & SRE_FLAG_IGNORECASE != 0 && flags & SRE_FLAG_LOCALE != 0 {
            return None;
        }
        pattern = p;
    };
    let iscased = iscased_for(flags);
    let cased = |c: u32| iscased.is_some_and(|f| f.iscased(c));
    match op {
        Op::Literal(av) => {
            if cased(*av) {
                return None;
            }
            Some(vec![SetItem::Literal(*av)])
        }
        Op::Branch(items) => {
            let mut charset = Vec::new();
            for p in items {
                match p.first()? {
                    Op::Literal(av) if !cased(*av) => charset.push(SetItem::Literal(*av)),
                    _ => return None,
                }
            }
            Some(charset)
        }
        Op::In(av) => {
            if let Some(f) = iscased {
                for item in av {
                    match *item {
                        SetItem::Literal(c) if f.iscased(c) => return None,
                        SetItem::Range(lo, hi) => {
                            if hi > 0xffff || (lo..=hi).any(|c| f.iscased(c)) {
                                return None;
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some(av.clone())
        }
        _ => None,
    }
}

fn compile_info(code: &mut Vec<u32>, pattern: &[Op], flags: u32, state: &State) {
    let (lo, hi) = getwidth(pattern, state);
    let hi = hi.min(MAXCODE as u128) as u32;
    if lo == 0 {
        code.extend([INFO, 4, 0, 0, hi]);
        return;
    }
    let mut prefix = Vec::new();
    let mut prefix_skip = None;
    let mut got_all = false;
    let mut charset = None;
    if !(flags & SRE_FLAG_IGNORECASE != 0 && flags & SRE_FLAG_LOCALE != 0) {
        (prefix, prefix_skip, got_all) = get_literal_prefix(pattern, flags);
        if prefix.is_empty() {
            charset = get_charset_prefix(pattern, flags);
        }
    }
    code.push(INFO);
    let skip = code.len();
    code.push(0);
    let charset = charset.filter(|c| !c.is_empty());
    let mut mask = 0;
    if !prefix.is_empty() {
        mask = SRE_INFO_PREFIX;
        if prefix_skip.is_none() && got_all {
            mask |= SRE_INFO_LITERAL;
        }
    } else if charset.is_some() {
        mask |= SRE_INFO_CHARSET;
    }
    code.push(mask);
    if lo < MAXCODE as u128 {
        code.push(lo as u32);
    } else {
        code.push(MAXCODE as u32);
        prefix.truncate(MAXCODE as usize);
    }
    code.push(hi);
    if !prefix.is_empty() {
        code.push(prefix.len() as u32);
        code.push(prefix_skip.unwrap_or(prefix.len()) as u32);
        code.extend(&prefix);
        code.extend(generate_overlap_table(&prefix));
    } else if let Some(charset) = charset {
        let (charset, _) = optimize_charset(&charset, None);
        compile_charset(&charset, flags, code);
    }
    code[skip] = (code.len() - skip) as u32;
}

/// _code(): the whole program. `flags` are the ones given to re.compile.
pub(crate) fn compile(p: &Parsed, flags: u32) -> Result<Vec<u32>, Error> {
    let flags = p.state.flags | flags;
    let mut code = Vec::new();
    compile_info(&mut code, &p.data, flags, &p.state);
    compile_ops(&mut code, &p.data, flags, &Ctx { state: &p.state })?;
    code.push(SUCCESS);
    Ok(code)
}
