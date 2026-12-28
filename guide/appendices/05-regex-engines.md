---
title: "Regex engines"
description: "The engines of the Regex Checker: what each one is, and what each one accepts"
order: 105
reviewed: 1.12.0 9a6983e2
---

<!-- topic: reference.regex -->
# Regex engines

The Regex Checker runs your pattern with the engines below. [09-tools.md](../09-tools.md#tools.regex) says how to use it.

---

<!-- topic: reference.regex.engines -->
## The engines

The eight in bold are chosen at first. A ≈ in Kairo means that another engine stands in, one that behaves almost the same.

| Flavour | Used by | What Kairo runs |
| --- | --- | --- |
| **JavaScript** | Browsers, Node, Find in a document | The engine of Kairo's own window |
| **Python** | The `re` module | Python 3.13's rules, built in |
| **PCRE2** | PHP, R, `grep -P`, nginx | PCRE2, built in |
| **Java** | `java.util.regex`, Kotlin | On a Mac a small program inside Kairo, on Linux your Java |
| **Windows / .NET** | C#, PowerShell | On a Mac a small program inside Kairo, on Linux your .NET SDK |
| **macOS / Swift** | `NSRegularExpression` | ICU, the copy that is in macOS. Not on Linux |
| **Linux grep -E** | GNU `grep -E`, `sed -E`, `awk` | On Linux the system's own. On a Mac ≈: that of macOS, set to behave almost the same |
| **PostgreSQL** | `~`, `regexp_matches`, `regexp_replace` | The engine of PostgreSQL 18, built in |
| Linux grep | GNU `grep`, `sed` | As Linux grep -E |
| macOS grep -E | BSD `grep -E` | On a Mac the system's own, as `grep` uses it. The Mac's `sed -E` accepts less. On Linux ≈: that of Linux |
| macOS grep | BSD `grep` | As macOS grep -E |
| Perl | Perl | The `perl` of your computer |
| Go ≈ | Go, RE2 | The engine of Rust, which has the same design, with Go's plain `\w`, `\d`, `\s` and `\b` |
| Rust | Rust, Find in many files | Rust's `regex`, built in |

**Settings** › **Tools** shows whether Java, .NET and Perl were found. You can give the path of those that are not built in. On Linux,
Java has to be version 20 or later, and .NET version 10 or later.

---

<!-- topic: reference.regex.syntax -->
## What each one accepts

"Yes" means accepted, "no" means refused or read as something else.

| In the pattern | Yes | With a limit | No |
| --- | --- | --- | --- |
| Lookahead `(?=…)` `(?!…)` | JavaScript, Python, PCRE2, Java, .NET, macOS / Swift, PostgreSQL, Perl | | grep, Go, Rust |
| Lookbehind `(?<=…)` `(?<!…)` | JavaScript, .NET | Python: fixed width. PCRE2, Java, macOS / Swift, Perl: limited length. PostgreSQL: no backreference inside | grep, Go, Rust |
| Backreference `\1` | All others | | Go, Rust |
| Named backreference `\k<n>` | JavaScript, PCRE2, Java, .NET, macOS / Swift, Perl | | Python, where it is `(?P=n)`, PostgreSQL, Go, Rust, grep |
| Named group `(?<n>…)` | JavaScript, PCRE2, Java, .NET, macOS / Swift, Perl, Go, Rust | | Python, PostgreSQL, grep |
| Named group `(?P<n>…)` | Python, PCRE2, Perl, Go, Rust | | JavaScript, Java, .NET, macOS / Swift, PostgreSQL, grep |
| Atomic group `(?>…)` | PCRE2, Java, .NET, macOS / Swift, Perl | Python: 3.11 or later | JavaScript, PostgreSQL, Go, Rust, grep |
| Possessive `*+` `++` `?+` | PCRE2, Java, macOS / Swift, Perl | Python: 3.11 or later | JavaScript, .NET, PostgreSQL, Go, Rust, grep |
| Flags inside `(?i)` | Python, PCRE2, Java, .NET, macOS / Swift, Perl, Go, Rust | JavaScript: only `(?i:…)`, in new engines. PostgreSQL: only at the start. macOS grep -E: not in `sed` | Linux grep, macOS grep without `-E` |
| Unicode property `\p{L}` | PCRE2, Java, .NET, macOS / Swift, Perl, Go, Rust | JavaScript: with the `u` flag | Python, PostgreSQL, grep |
| Lazy `*?` `+?` | All others | macOS grep -E: not in `sed` | Linux grep, macOS grep without `-E` |
| Word boundary `\b` | All others | macOS grep: not in `sed` | PostgreSQL, where it is `\y` |
| `\d` `\w` `\s` | Python, .NET, macOS / Swift, PostgreSQL, Rust | Linux grep: no `\d`. JavaScript, PCRE2, Java, Go: plain letters and digits. Perl: depends on the text. macOS grep: plain letters and digits, and not in `sed` | |
| Start and end `\A` `\z` `\Z` | PCRE2, Java, .NET, macOS / Swift, Perl | Python: no `\z`. Go, Rust: no `\Z`. PostgreSQL: no `\z` | JavaScript, grep |
| Recursion `(?R)` | PCRE2, Perl | | All others |
| Condition `(?(1)…)` | Python, PCRE2, .NET, Perl | | All others |
| Class `[[:digit:]]` | All others | | JavaScript, Python, Java, .NET |

"grep" here means the four grep flavours together. For PCRE2 and Java, the `u` flag makes `\d`, `\w` and `\s` take in letters and digits of
every script.

Kairo has this table inside and uses it for **Explain** and for the remarks in **Results**. If it and an engine do not agree, the engine is
right, except for a flavour with ≈: there the table is.

---

<!-- topic: reference.regex.flags -->
## The flags

| Flag | What it does | Not in |
| --- | --- | --- |
| `i` | Ignores capitals | |
| `m` | `^` and `$` match at every line | |
| `s` | `.` matches a line break too | grep |
| `x` | Spaces and `#` comments in the pattern do not count | JavaScript, grep |
| `u` | Unicode mode, for JavaScript, PCRE2, Java and macOS / Swift | |

While `s` or `x` is on, an engine that does not have it refuses the pattern. The engines without a Unicode mode ignore `u`.

---

<!-- topic: reference.regex.replacement -->
## The replacement

You write it as in JavaScript, and Kairo translates it:

| Flavour | Group 1 | A named group | The whole match |
| --- | --- | --- | --- |
| JavaScript | `$1` | `$<name>` | `$&` |
| Python | `\g<1>` | `\g<name>` | `\g<0>` |
| PCRE2, .NET, Go, Rust | `${1}` | `${name}` | `${0}` |
| Java, macOS / Swift | `$1` | `${name}` | `$0` |
| Perl | `${1}` | `$+{name}` | `$&` |
| PostgreSQL | `\1` | Not possible | `\&` |
| `sed`, for the grep flavours | `\1` | Not possible | `&` |

In PostgreSQL and `sed` you can use groups 1 to 9 only.

---

<!-- topic: reference.regex.limits -->
## Limits

- **Text:** the first 2 MB.
- **Matches:** a list shows 200. Counting stops at 100,000, and a `+` follows the number.
- **Time:** a built-in engine has 250 ms. Java, .NET and Perl have a few seconds more for their start. On Linux your own Java and .NET
  compile a small program first: Java has 8 seconds for it, .NET 30. The results of the others are shown meanwhile.
- **Views:** **Differences** shows 300 rows, **Replace** the first 6 changed lines.
- **Letters beyond ASCII:** the grep flavours work byte by byte. `.` matches one byte, not a whole `é`.
