//! Which SQL Kairo may keep by itself: the query history here, and the text of a database tab in the
//! page (`ui/src/sessions/lib/secretText.ts`, the same rule; owner, 2026-12-27). Both are tested with
//! `secrets_examples.json`. It cannot know a short secret with nothing beside it that says so.

use regex::{Regex, RegexBuilder};
use std::sync::LazyLock;

/// The rule's number: a store cleaned by an older one is cleaned again (`store/queries.rs`).
pub const RULE: i64 = 1;

const NAME: &str = r"(?:tokens?|secrets?|credentials?|(?:api|access|private|secret|auth|client|encryption|signing)[ _-]?keys?)";

/// What one pattern may take in memory, for as long as Kairo runs: a long `{1,8000}` takes 20 MB.
const MAX_PATTERN: usize = 1 << 20;

/// `\b` is ASCII's, as in the page: a letter of another script right before a token does not hide it.
fn re(pattern: &str) -> Regex {
    RegexBuilder::new(&pattern.replace("NAME", NAME).replace(r"\b", r"(?-u:\b)")).size_limit(MAX_PATTERN).build().expect("a pattern of the rule")
}

static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)password|passwd|pwd|passphrase"));
/// Tokens and keys that are known by how they begin.
static SHAPE: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"\b(?:gh[pousr]_[A-Za-z0-9]{20}|github_pat_[A-Za-z0-9_]{20}|glpat-[A-Za-z0-9_-]{20}|xox[abeprs]-[A-Za-z0-9-]{10}|(?:AKIA|ASIA)[A-Z0-9]{16}",
        r"|AIza[A-Za-z0-9_-]{30}|sk-[A-Za-z0-9_-]{20}|hv[sbr]\.[A-Za-z0-9_-]{20}|eyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8}|(?i:bearer)\s+[A-Za-z0-9_.~+/=-]{16})",
        r"|-----BEGIN [A-Z ]{0,30}PRIVATE KEY",
    ))
});
/// A name that says secret, set to or compared with a quoted value.
static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r#"(?i)NAME["'`\]]?\s{0,20}(?:\)\s{0,20}){0,3}(?:::\s{0,5}[a-z_]{1,30}\s{0,20})?"#,
        r#"(?:(?:=>|:=|<>|!=|!?~\*?|=|:|\b(?:to|(?:not\s{1,20})?(?:in|i?like|similar\s{1,20}to))\b)\s{0,20}\(?\s{0,20}(?:(?:e|n|b|x|u&)?'[^']|\$[a-z0-9_]{0,60}\$[^$])|:\s{0,20}"[^"])"#,
        r"|\bset_config\s{0,20}\(\s{0,20}'[^']{0,200}NAME'\s{0,20},\s{0,20}'[^']",
    ))
});
/// An INSERT up to its columns: [`columns_of_insert`].
static INSERT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\binsert\s{1,20}(?:or\s{1,20}[a-z]{1,20}\s{1,20})?into\s{1,20}[^()';]{1,300}\("));
/// Longer lists of columns are not read; `secretText.ts` has it in its pattern.
const MAX_COLUMNS: usize = 8000;
static COLUMN: LazyLock<Regex> = LazyLock::new(|| re(r#"(?i)NAME["`\]]?\s*$"#));
static NAMED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)NAME(?:[^a-z0-9_]|$)"));
static LONG: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9+/_=-]{20,}"));
static UUID: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$"));
static DATE: LazyLock<Regex> = LazyLock::new(|| re(r"^\d{4}-\d\d-\d\d"));

/// ``{{ask:Label:`default`}}``: its default is a value like a quoted one.
static ASK: LazyLock<Regex> = LazyLock::new(|| re(r"\{\{ask:([^{}\n]*?):`([^\n]*?)`\}\}"));

/// Whether a text may hold a password, a token or a key.
pub fn may_hold_secret(text: &str) -> bool {
    let named = ASK.captures_iter(text).any(|c| !c[2].is_empty() && NAMED.is_match(&c[1]));
    let sql = &*ASK.replace_all(text, |c: &regex::Captures| format!("'{}'", c[2].replace('\'', "''")));
    named || WORD.is_match(text) || text.split("://").skip(1).any(login_in_address) || SHAPE.is_match(text) || ASSIGNED.is_match(sql) || values_give_away(sql, 3)
}

/// Whether what follows `://` starts with `user:password@`. The password may hold anything but a
/// space or a quote, so the last `@` before one of those counts.
fn login_in_address(rest: &str) -> bool {
    let address = rest.split(|c: char| c.is_whitespace() || c == '\'' || c == '"').next().unwrap_or_default();
    address.rsplit_once('@').is_some_and(|(login, _)| login.contains(':'))
}

/// `deep`: how far to look into SQL inside a quoted value.
fn values_give_away(sql: &str, deep: u8) -> bool {
    statements(sql).into_iter().any(|(text, values)| {
        let named = NAMED.is_match(text);
        let column = columns_of_insert(text).is_some_and(|c| c.split(',').any(|c| COLUMN.is_match(c)));
        values.into_iter().any(|v| {
            let words = v.contains(char::is_whitespace);
            // What a `$$…$$` holds may be SQL of its own.
            if words && v.contains('\'') {
                return deep > 0 && values_give_away(v, deep - 1);
            }
            (!words && column && v.chars().count() >= 8 && v.contains(|c: char| c.is_ascii_digit()) && !DATE.is_match(v)) || LONG.find_iter(v).any(|m| random(m.as_str(), named && !words))
        })
    })
}

/// What stands between the brackets after `insert into …`, with no bracket in it.
fn columns_of_insert(text: &str) -> Option<&str> {
    INSERT.find_iter(text).find_map(|m| {
        let (list, _) = text[m.end()..].split_once(['(', ')'])?;
        let closed = text[m.end() + list.len()..].starts_with(')');
        (closed && !list.is_empty() && list.chars().nth(MAX_COLUMNS).is_none()).then_some(list)
    })
}

/// Letters and digits in no order, as a made token has them. An id or a checksum looks so too: it
/// counts only beside a name that says secret.
fn random(s: &str, named: bool) -> bool {
    let hex = |lower: bool| s.bytes().all(|b| b.is_ascii_digit() || if lower { (b'a'..=b'f').contains(&b) } else { (b'A'..=b'F').contains(&b) });
    if !s.bytes().any(|b| b.is_ascii_digit()) || !s.bytes().any(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    if UUID.is_match(s) || hex(true) || hex(false) {
        return named;
    }
    let kind = |b: u8| if b.is_ascii_digit() { 1 } else if b.is_ascii_uppercase() { 2 } else { 3 * u8::from(b.is_ascii_lowercase()) };
    // From a capital to a small letter is how a word begins.
    s.as_bytes().windows(2).filter(|w| matches!((kind(w[0]), kind(w[1])), (a, b) if a != b && a != 0 && b != 0 && (a, b) != (2, 3))).count() >= 5
}

/// Each statement and the quoted values in it; comments hold none.
fn statements(sql: &str) -> Vec<(&str, Vec<&str>)> {
    let b = sql.as_bytes();
    let to = |what: &str, from: usize| sql[from..].find(what).map_or(sql.len(), |n| from + n);
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
    let word_end = |from: usize| b[from..].iter().position(|c| !word(*c)).map_or(b.len(), |n| from + n);
    let (mut out, mut start, mut values, mut i) = (vec![], 0, vec![], 0);
    while i < b.len() {
        match b[i] {
            b'-' if b[i..].starts_with(b"--") => i = to("\n", i),
            b'/' if b[i..].starts_with(b"/*") => i = to("*/", i + 2) + 1,
            b'"' => i = to("\"", i + 1),
            b'\'' => {
                let from = i + 1;
                // In `E'…'` a backslash takes the next character.
                let escapes = i > 0 && matches!(b[i - 1], b'e' | b'E') && !(i > 1 && word(b[i - 2]));
                i = from;
                while i < b.len() && (b[i] != b'\'' || b.get(i + 1) == Some(&b'\'')) {
                    i += if b[i] == b'\'' || (escapes && b[i] == b'\\') { 2 } else { 1 };
                }
                values.push(&sql[from..i.min(sql.len())]);
            }
            b'$' => {
                let n = b[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
                if b.get(i + 1 + n) == Some(&b'$') && !b[i + 1].is_ascii_digit() {
                    let (tag, from) = (&sql[i..i + n + 2], i + n + 2);
                    let end = to(tag, from);
                    values.push(&sql[from..end]);
                    i = end + tag.len() - 1;
                } else {
                    i = word_end(i) - 1;
                }
            }
            b';' => {
                out.push((&sql[start..i], std::mem::take(&mut values)));
                start = i + 1;
            }
            // A `$` inside a name begins nothing.
            c if word(c) => i = word_end(i) - 1,
            _ => {}
        }
        i += 1;
    }
    out.push((&sql[start.min(sql.len())..], values));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `{36}`: 36 characters of a token.
    fn made_up(s: &str) -> String {
        let token: String = "q8Zt41LmX0vR7bKd2nYw".repeat(4);
        Regex::new(r"\{(\d+)\}").unwrap().replace_all(s, |c: &regex::Captures| token[..c[1].parse::<usize>().unwrap()].to_string()).into_owned()
    }

    #[test]
    fn the_examples() {
        let all: serde_json::Value = serde_json::from_str(include_str!("secrets_examples.json")).unwrap();
        for (list, holds) in [("left_out", true), ("kept", false)] {
            let wrong: Vec<String> = all[list].as_array().unwrap().iter().map(|s| made_up(s.as_str().unwrap())).filter(|s| may_hold_secret(s) != holds).collect();
            assert!(wrong.is_empty(), "{list}: {wrong:#?}");
        }
    }

    #[test]
    fn the_columns_of_an_insert() {
        let long = |n: usize| format!("insert into t ({})", "é".repeat(n));
        assert_eq!(columns_of_insert("INSERT or replace into \"t\" (a, token) values (1, 2)"), Some("a, token"));
        assert_eq!(columns_of_insert("insert into t (f(x)) select 1 insert into apps (token) values (1)"), Some("token"));
        for none in ["insert into t values (1", "insert into t () values (1)", "insert into t (a", "select (a)", &long(MAX_COLUMNS + 1)] {
            assert_eq!(columns_of_insert(none), None, "{none:.60}");
        }
        assert!(columns_of_insert(&long(MAX_COLUMNS)).is_some());
    }

    #[test]
    fn a_text_that_ends_anywhere() {
        let text = "select 'é''x', $a$ ü $a$, \"n\", $1 -- é\n/* é */ ; insert into é (token) values ('x1234567')";
        for (i, _) in text.char_indices() {
            may_hold_secret(&text[..i]);
        }
        assert!(may_hold_secret(text));
    }

    #[test]
    fn a_long_text_takes_no_time() {
        let from = std::time::Instant::now();
        for s in ["://a:", "insert into a (", "token ", "'x' ", "$$ ' ", "$a$ ' $b$ ", "aB3-"] {
            may_hold_secret(&s.repeat(100_000 / s.len()));
        }
        assert!(from.elapsed().as_secs() < 5, "{:?}", from.elapsed());
    }
}
