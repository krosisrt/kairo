//! Replacement templates in each built-in engine's own syntax.
//!
//! - Rust / Go: `$1`, `${1}`, `$name`, `${name}`, `$$` (a name
//!   after `$` takes every letter, digit and `_`: `$1a` is the group "1a").
//! - PCRE2 (PHP's preg_replace): `$1`, `${1}`, `${name}`, `\1`, `$$` (digits only after a bare `$`).
//! - PostgreSQL (regexp_replace): `\1`…`\9`, `\&` for the whole match, `\\` for a backslash.
//! - POSIX (sed): `\1`…`\9`, `&` for the whole match, `\&` for a literal `&`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Rust,
    Pcre2,
    Ruby,
    Sed,
    Postgres,
}

/// A reference to a group: by number (0 = the whole match) or by name.
pub enum Ref<'a> {
    Num(usize),
    Name(&'a str),
}

/// Expand `tpl`; `group` returns a group's text ("" for a group that didn't take part).
pub fn expand(tpl: &str, style: Style, group: &dyn Fn(Ref) -> Option<String>) -> String {
    let get = |r: Ref| group(r).unwrap_or_default();
    let c: Vec<char> = tpl.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let digits = |from: usize| -> (usize, usize) {
        let mut j = from;
        while j < c.len() && c[j].is_ascii_digit() {
            j += 1;
        }
        (j, c[from..j].iter().collect::<String>().parse().unwrap_or(0))
    };
    while i < c.len() {
        let ch = c[i];
        match style {
            Style::Rust | Style::Pcre2 if ch == '$' => {
                if c.get(i + 1) == Some(&'$') {
                    out.push('$');
                    i += 2;
                } else if c.get(i + 1) == Some(&'{') {
                    if let Some(close) = c[i + 2..].iter().position(|&x| x == '}') {
                        let name: String = c[i + 2..i + 2 + close].iter().collect();
                        out += &match name.parse::<usize>() {
                            Ok(n) => get(Ref::Num(n)),
                            Err(_) => get(Ref::Name(&name)),
                        };
                        i += 3 + close;
                    } else {
                        out.push('$');
                        i += 1;
                    }
                } else if style == Style::Rust {
                    let mut j = i + 1;
                    while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_') {
                        j += 1;
                    }
                    if j == i + 1 {
                        out.push('$');
                        i += 1;
                    } else {
                        let name: String = c[i + 1..j].iter().collect();
                        out += &match name.parse::<usize>() {
                            Ok(n) => get(Ref::Num(n)),
                            Err(_) => get(Ref::Name(&name)),
                        };
                        i = j;
                    }
                } else {
                    let (j, n) = digits(i + 1);
                    if j == i + 1 {
                        out.push('$');
                        i += 1;
                    } else {
                        out += &get(Ref::Num(n));
                        i = j;
                    }
                }
            }
            Style::Pcre2 | Style::Ruby | Style::Sed | Style::Postgres if ch == '\\' => {
                let next = c.get(i + 1).copied();
                match next {
                    Some(d) if d.is_ascii_digit() => {
                        // sed and Ruby: one digit; PCRE2: as many as there are.
                        let (j, n) = if style == Style::Pcre2 { digits(i + 1) } else { (i + 2, d.to_digit(10).unwrap() as usize) };
                        out += &get(Ref::Num(n));
                        i = j;
                    }
                    Some('k') if style == Style::Ruby && c.get(i + 2) == Some(&'<') => {
                        if let Some(close) = c[i + 3..].iter().position(|&x| x == '>') {
                            let name: String = c[i + 3..i + 3 + close].iter().collect();
                            out += &get(Ref::Name(&name));
                            i += 4 + close;
                        } else {
                            out.push('\\');
                            i += 1;
                        }
                    }
                    Some('&') if style == Style::Sed => {
                        out.push('&');
                        i += 2;
                    }
                    Some('&') if style == Style::Postgres => {
                        out += &get(Ref::Num(0));
                        i += 2;
                    }
                    Some('n') if style == Style::Sed => {
                        out.push('\n');
                        i += 2;
                    }
                    Some('\\') => {
                        out.push('\\');
                        i += 2;
                    }
                    _ => {
                        out.push('\\');
                        i += 1;
                    }
                }
            }
            Style::Sed if ch == '&' => {
                out += &get(Ref::Num(0));
                i += 1;
            }
            _ => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(r: Ref) -> Option<String> {
        match r {
            Ref::Num(0) => Some("2026-11-13".into()),
            Ref::Num(1) => Some("2026".into()),
            Ref::Num(2) => Some("11".into()),
            Ref::Num(3) => Some("13".into()),
            Ref::Name("y") => Some("2026".into()),
            _ => None,
        }
    }

    #[test]
    fn each_style_reads_its_own_syntax() {
        assert_eq!(expand("$3/$2/$1", Style::Rust, &caps), "13/11/2026");
        assert_eq!(expand("${3}x $$ ${y}", Style::Rust, &caps), "13x $ 2026");
        // Rust: `$1a` is a group named "1a" (empty); PCRE2: group 1 then "a".
        assert_eq!(expand("$1a", Style::Rust, &caps), "");
        assert_eq!(expand("$1a", Style::Pcre2, &caps), "2026a");
        assert_eq!(expand("\\3/\\2/\\1", Style::Ruby, &caps), "13/11/2026");
        assert_eq!(expand("\\k<y>!", Style::Ruby, &caps), "2026!");
        assert_eq!(expand("[&] \\& \\1", Style::Sed, &caps), "[2026-11-13] & 2026");
        // PostgreSQL: & is literal, \& is the whole match.
        assert_eq!(expand("[&] \\& \\1", Style::Postgres, &caps), "[&] 2026-11-13 2026");
    }
}
