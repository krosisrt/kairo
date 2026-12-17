//! Replacements as re.sub reads a str template: _parser.parse_template()
//! (`\1`, `\g<1>`, `\g<name>`, octal and character escapes, with its errors), then
//! the expansion `_sre.template` does (a group that took no part gives "").

use super::constants::MAXGROUPS;
use super::parser::{int_of, is_ascii_decimal, py_repr, simple_escape, Error, Tokenizer, DIGITS, OCTDIGITS, R};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Piece {
    Literal(String),
    Group(usize),
}

/// _parser.parse_template(): literals and group references.
pub(crate) fn parse_template(template: &[char], groups: usize, groupindex: &[(String, usize)]) -> R<Vec<Piece>> {
    let mut s = Tokenizer::new(template)?;
    let mut result = Vec::new();
    let mut literal = String::new();
    let addgroup = |s: &Tokenizer, result: &mut Vec<Piece>, literal: &mut String, index: u64, spelled: &str, pos: usize| {
        if index > groups as u64 {
            return Err(s.error(&format!("invalid group reference {spelled}"), pos));
        }
        result.push(Piece::Literal(std::mem::take(literal)));
        result.push(Piece::Group(index as usize));
        Ok(())
    };
    while let Some(this) = s.get()? {
        let Some(c) = this.esc() else {
            literal.push(this.0);
            continue;
        };
        if c == 'g' {
            if !s.matches('<')? {
                return Err(s.error("missing <", 0));
            }
            let name = s.getuntil('>', "group name")?;
            let nlen = name.chars().count();
            let (index, spelled);
            if !is_ascii_decimal(&name) {
                s.checkgroupname(&name, 1)?;
                match groupindex.iter().find(|(n, _)| *n == name) {
                    Some(&(_, g)) => {
                        index = g as u64;
                        spelled = g.to_string();
                    }
                    None => return Err(Error::bare(format!("unknown group name {}", py_repr(&name)))),
                }
            } else {
                let (sp, v) = int_of(&name);
                index = v.unwrap_or(u64::MAX);
                if index >= MAXGROUPS {
                    return Err(s.error(&format!("invalid group reference {sp}"), nlen + 1));
                }
                spelled = sp;
            }
            addgroup(&s, &mut result, &mut literal, index, &spelled, nlen + 1)?;
        } else if c == '0' {
            let mut digits = String::from("0");
            if s.next_in(OCTDIGITS) {
                digits.push(s.get()?.expect("a digit").0);
                if s.next_in(OCTDIGITS) {
                    digits.push(s.get()?.expect("a digit").0);
                }
            }
            let v = u32::from_str_radix(&digits, 8).unwrap_or(0) & 0xff;
            literal.push(char::from_u32(v).unwrap_or('\0'));
        } else if c.is_ascii_digit() {
            let mut this_s = format!("\\{c}");
            let mut isoctal = false;
            if s.next_in(DIGITS) {
                let d = s.get()?.expect("a digit").0;
                this_s.push(d);
                if OCTDIGITS.contains(c) && OCTDIGITS.contains(d) && s.next_in(OCTDIGITS) {
                    this_s.push(s.get()?.expect("a digit").0);
                    isoctal = true;
                    let v = u32::from_str_radix(&this_s[1..], 8).unwrap_or(0);
                    if v > 0o377 {
                        return Err(s.error(&format!("octal escape value {this_s} outside of range 0-0o377"), this_s.len()));
                    }
                    literal.push(char::from_u32(v).unwrap_or('\0'));
                }
            }
            if !isoctal {
                let (spelled, v) = int_of(&this_s[1..]);
                addgroup(&s, &mut result, &mut literal, v.unwrap_or(0), &spelled, this_s.len() - 1)?;
            }
        } else if let Some(v) = simple_escape(c) {
            literal.push(char::from_u32(v).expect("an ASCII escape"));
        } else if c.is_ascii_alphabetic() {
            return Err(s.error(&format!("bad escape {this}"), 2));
        } else {
            literal.push('\\');
            literal.push(c);
        }
    }
    result.push(Piece::Literal(literal));
    Ok(result)
}

/// Expand a parsed template; `group(i)` is group i's text, None when it took no part.
pub(crate) fn expand(pieces: &[Piece], group: &dyn Fn(usize) -> Option<String>) -> String {
    let mut out = String::new();
    for p in pieces {
        match p {
            Piece::Literal(s) => out.push_str(s),
            Piece::Group(i) => {
                if let Some(t) = group(*i) {
                    out.push_str(&t);
                }
            }
        }
    }
    out
}
