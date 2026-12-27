use super::*;

fn req(pattern: &str, text: &str, engines: &[Engine]) -> CheckRequest {
    CheckRequest {
        pattern: pattern.into(),
        flags: Flags::default(),
        text: text.into(),
        replace: HashMap::new(),
        engines: engines.to_vec(),
        timeout_ms: Some(2000),
        process_timeout_ms: Some(10_000),
        paths: HashMap::new(),
    }
}

fn spans(r: &EngineResult) -> Vec<(usize, usize)> {
    r.matches.iter().map(|m| (m.span.start, m.span.end)).collect()
}

const BUILTIN: &[Engine] = &[Engine::Rust, Engine::Go, Engine::Pcre2, Engine::PosixEre, Engine::GnuEre, Engine::Postgres];

#[test]
fn every_builtin_engine_finds_plain_matches() {
    let log = "login user_id=4821\nsession user_id=4821\ndenied user_id=77\n";
    let out = check(&req("user_id=[0-9]+", log, BUILTIN));
    assert_eq!(out.len(), BUILTIN.len());
    for r in &out {
        assert!(matches!(r.outcome, Outcome::Matched), "{:?}: {:?}", r.engine, r.outcome);
        assert_eq!(r.total, 3, "{:?}", r.engine);
        assert_eq!(spans(r)[0], (6, 18), "{:?}", r.engine);
        assert!(!r.version.is_empty());
    }
}

#[test]
fn lookbehind_splits_the_flavours() {
    let out = check(&req(r"(?<=user_id=)(\d+)", "a user_id=4821 b user_id=77", BUILTIN));
    let by = |e: Engine| out.iter().find(|r| r.engine == e).unwrap();
    for e in [Engine::Pcre2, Engine::Postgres] {
        let r = by(e);
        assert!(matches!(r.outcome, Outcome::Matched), "{e:?}: {:?}", r.outcome);
        assert_eq!(spans(r), vec![(10, 14), (25, 27)], "{e:?}");
        assert_eq!(r.matches[0].groups[0].span, Some(Span { start: 10, end: 14 }), "{e:?}");
    }
    for e in [Engine::Rust, Engine::Go, Engine::PosixEre] {
        assert!(matches!(by(e).outcome, Outcome::Rejected { .. }), "{e:?}: {:?}", by(e).outcome);
    }
}

#[test]
fn named_groups() {
    let out = check(&req(r"(?<id>\d+)", "x 42", &[Engine::Rust, Engine::Pcre2, Engine::Postgres]));
    let by = |e: Engine| out.iter().find(|r| r.engine == e).unwrap();
    for e in [Engine::Rust, Engine::Pcre2] {
        assert_eq!(by(e).matches[0].groups[0].name.as_deref(), Some("id"), "{e:?}");
    }
    // PostgreSQL has no named groups: (?< starts a lookbehind there, and this one is malformed.
    assert!(matches!(by(Engine::Postgres).outcome, Outcome::Rejected { .. }), "{:?}", by(Engine::Postgres).outcome);
}

#[test]
fn postgres_word_anchors_and_modes() {
    // \m and \M are PostgreSQL's start- and end-of-word anchors.
    let res = &check(&req(r"\mcat\M", "cat concat cat.", &[Engine::Postgres]))[0];
    assert_eq!(spans(res), vec![(0, 3), (11, 14)], "{:?}", res.outcome);
    // ^ per line only with m; . crosses a newline only with s.
    let mut r = req("^b.c", "a\nb\nc", &[Engine::Postgres]);
    assert_eq!(check(&r)[0].total, 0);
    r.flags = Flags { m: true, s: true, ..Default::default() };
    assert_eq!(check(&r)[0].total, 1);
    // Classes follow Unicode, as in a UTF-8 database.
    assert_eq!(check(&req("[[:alpha:]]+", "naïve 42", &[Engine::Postgres]))[0].total, 1);
}

#[test]
fn positions_are_utf16_units() {
    // é is 2 bytes / 1 unit, 😀 is 4 bytes / 2 units.
    let text = "é😀 user=42";
    for r in check(&req("[0-9]+", text, BUILTIN)) {
        assert_eq!(spans(&r), vec![(9, 11)], "{:?}", r.engine);
    }
}

#[test]
fn word_characters_differ() {
    let out = check(&req(r"\w+", "naïve café", &[Engine::Rust, Engine::Pcre2, Engine::Postgres]));
    let total = |e: Engine| out.iter().find(|r| r.engine == e).unwrap().total;
    assert_eq!(total(Engine::Rust), 2); // Unicode by default
    assert_eq!(total(Engine::Pcre2), 3); // ASCII \w without UCP: na, ve, caf
    assert_eq!(total(Engine::Postgres), 2); // Unicode classes
    let mut ucp = req(r"\w+", "naïve café", &[Engine::Pcre2]);
    ucp.flags.u = true;
    assert_eq!(check(&ucp)[0].total, 2);
}

#[test]
fn errors_say_where() {
    let out = check(&req("a(b", "", &[Engine::Pcre2, Engine::Rust, Engine::PosixEre, Engine::Postgres]));
    for r in &out {
        match &r.outcome {
            Outcome::Rejected { message, .. } => assert!(!message.is_empty(), "{:?}", r.engine),
            o => panic!("{:?} accepted a(b: {o:?}", r.engine),
        }
    }
    let pcre = out.iter().find(|r| r.engine == Engine::Pcre2).unwrap();
    assert!(matches!(pcre.outcome, Outcome::Rejected { at: Some(3), .. }), "{:?}", pcre.outcome);
}

#[test]
fn runaway_patterns_are_stopped_not_hung() {
    let text = format!("{}!", "a".repeat(30));
    let started = Instant::now();
    let mut r = req("^(a+)+$", &text, &[Engine::Rust, Engine::Pcre2, Engine::Postgres]);
    r.timeout_ms = Some(300);
    let out = check(&r);
    assert!(started.elapsed() < Duration::from_secs(3));
    let by = |e: Engine| &out.iter().find(|r| r.engine == e).unwrap().outcome;
    assert!(matches!(by(Engine::Rust), Outcome::Matched)); // linear time: just no match
    for e in [Engine::Pcre2, Engine::Postgres] {
        assert!(matches!(by(e), Outcome::Stopped { .. } | Outcome::Matched), "{e:?}: {:?}", by(e));
    }
    // A backreference makes PostgreSQL backtrack; the deadline stops it.
    let mut slow = req(r"^(a*)*\1b$", &"a".repeat(28), &[Engine::Postgres]);
    slow.timeout_ms = Some(200);
    let started = Instant::now();
    let res = &check(&slow)[0];
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", res.outcome);
}

#[test]
fn replacements_use_each_engines_syntax() {
    let mut r = req(r"(\d{4})-(\d{2})-(\d{2})", "on 2026-11-13.", &[]);
    for (e, tpl) in [
        (Engine::Rust, "${3}/${2}/${1}"),
        (Engine::Pcre2, "$3/$2/$1"),
        (Engine::Postgres, r"\3/\2/\1"),
    ] {
        r.engines.push(e);
        r.replace.insert(e, tpl.into());
    }
    let mut posix = req("([0-9]{4})-([0-9]{2})-([0-9]{2})", "on 2026-11-13.", &[Engine::PosixEre]);
    posix.replace.insert(Engine::PosixEre, r"\3/\2/\1".into());
    for res in check(&r).into_iter().chain(check(&posix)) {
        assert_eq!(res.replaced.as_deref(), Some("on 13/11/2026."), "{:?}", res.engine);
    }
}

#[test]
fn flags_apply() {
    let mut r = req("^b.c$", "a\nB\nC\nb\nc", &[Engine::Rust, Engine::Pcre2, Engine::Postgres]);
    r.flags = Flags { i: true, m: true, s: true, x: false, u: false };
    for res in check(&r) {
        assert_eq!(res.total, 2, "{:?}", res.engine); // B\nC and b\nc
    }
}

#[test]
fn installed_languages_are_reported_when_missing() {
    let mut r = req("a", "a", &[Engine::Java]);
    r.paths.insert(Engine::Java, "/nonexistent/java".into());
    assert!(matches!(check(&r)[0].outcome, Outcome::NotInstalled { .. }));
}

#[test]
fn perl_when_present() {
    // CI images have perl; skip quietly where they don't.
    if !detect(Engine::Perl, None).found {
        eprintln!("perl not found: skipped");
        return;
    }
    let mut r = req(r"(?<=user_id=)(\d+)", "é user_id=4821 x user_id=77", &[Engine::Perl]);
    r.replace.insert(Engine::Perl, "[$1]".into());
    let res = &check(&r)[0];
    assert!(matches!(res.outcome, Outcome::Matched), "{:?}", res.outcome);
    assert_eq!(spans(res), vec![(10, 14), (25, 27)]);
    assert_eq!(res.matches[0].groups[0].span, Some(Span { start: 10, end: 14 }));
    assert_eq!(res.replaced.as_deref(), Some("é user_id=[4821] x user_id=[77]"));
    let bad = &check(&req("a(b", "", &[Engine::Perl]))[0];
    assert!(matches!(bad.outcome, Outcome::Rejected { .. }), "{:?}", bad.outcome);
}

#[test]
fn python_is_built_in() {
    let _one = super::python::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert!(!Engine::Python.is_external());
    let mut r = req(r"(?P<id>\d+)", "é 42", &[Engine::Python]);
    r.replace.insert(Engine::Python, r"<\g<id>>".into());
    let res = &check(&r)[0];
    assert!(matches!(res.outcome, Outcome::Matched), "{:?}", res.outcome);
    assert_eq!(res.version, "Python 3.13 re (built in)");
    assert_eq!(spans(res), vec![(2, 4)]);
    assert_eq!(res.matches[0].groups[0].name.as_deref(), Some("id"));
    assert_eq!(res.replaced.as_deref(), Some("é <42>"));
    // Python 3.13 has no (?<name>…): CPython's message and position.
    let named = &check(&req(r"(?<id>\d+)", "42", &[Engine::Python]))[0];
    match &named.outcome {
        Outcome::Rejected { message, at } => {
            assert_eq!(message, "unknown extension ?<i at position 1");
            assert_eq!(*at, Some(1));
        }
        o => panic!("{o:?}"),
    }
}

/// A program that answers as Java does, after `sleep` seconds.
fn java(dir: &std::path::Path, version: &str, sleep: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("java");
    std::fs::write(
        &p,
        format!("#!/bin/sh\n[ \"$1\" = -version ] && {{ echo 'openjdk version \"{version}\" 2023-04-18' >&2; exit 0; }}\ncat >/dev/null\nsleep {sleep}\necho '{{\"ok\":true,\"matches\":[],\"total\":7}}'\n"),
    )
    .unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.display().to_string()
}

#[test]
fn an_installed_java_gets_the_time_it_needs() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = req("a", "a", &[Engine::Java]);
    r.process_timeout_ms = Some(300);
    r.paths.insert(Engine::Java, java(dir.path(), "21.0.1", "2"));
    let res = &check(&r)[0];
    assert_eq!(res.total, 7, "{:?}", res.outcome);
}

#[test]
fn an_old_java_is_said_to_be_too_old() {
    for v in ["17.0.9", "1.8.0_392"] {
        let dir = tempfile::tempdir().unwrap();
        let mut r = req("a", "a", &[Engine::Java]);
        r.paths.insert(Engine::Java, java(dir.path(), v, "0"));
        match &check(&r)[0].outcome {
            Outcome::NotInstalled { hint } => assert!(hint.contains("Java 20"), "{hint}"),
            o => panic!("{v}: {o:?}"),
        }
    }
}

#[test]
fn go_has_ascii_shorthands_and_no_x_flag() {
    let all = |p: &str| check(&req(p, "é1 ٣ b[", &[Engine::Go]))[0].matches.iter().map(|m| (m.span.start, m.span.end)).collect::<Vec<_>>();
    assert_eq!(all(r"\w+"), [(1, 2), (5, 6)]);
    assert_eq!(all(r"\d"), [(1, 2)]);
    assert_eq!(all(r"[\w]"), [(1, 2), (5, 6)]);
    assert_eq!(all(r"[^\W]"), [(1, 2), (5, 6)]);
    assert_eq!(all(r"\bb"), [(5, 6)]);
    assert_eq!(all(r"é\b"), [(0, 1)]); // é is no word character, the 1 after it is
    assert_eq!(all(r"[[]"), [(6, 7)]); // a [ in a set is itself
    assert_eq!(all(r"\pL"), [(0, 1), (5, 6)]);
    // `--` in a set: a range from or to a -, not a set operation.
    let set = |p: &str| check(&req(p, "+,-.a", &[Engine::Go]))[0].matches.len();
    assert_eq!((set("[+--]"), set("[--a]"), set("[a--]"), set("[,-]")), (3, 3, 0, 2));
    let mut r = req("a", "a", &[Engine::Go]);
    r.flags.x = true;
    assert!(matches!(check(&r)[0].outcome, Outcome::Rejected { .. }));
}

#[test]
fn gnu_patterns_are_written_for_the_macs_engine() {
    use super::builtin::as_gnu;
    let ere = |p: &str| as_gnu(p, true);
    assert_eq!(ere(r"x\d+\w\t").as_deref(), Ok(r"xd+\wt")); // \d and \t are plain letters there
    assert_eq!(ere(r"[\d]\.\1").as_deref(), Ok(r"[\d]\.\1"));
    assert_eq!(ere("ab*?c").as_deref(), Ok("a(?:b*)?c")); // no lazy ones: a quantifier of a quantifier
    assert_eq!(ere("(ab){2}?|[]*]++").as_deref(), Ok("(?:(ab){2})?|(?:[]*]+)+"));
    assert_eq!(ere("a{,3}b{x").as_deref(), Ok("a{0,3}b{x"));
    for p in ["(?:a)", "(?i)a", "(?=a)", "*a", "a|+b"] {
        assert!(ere(p).is_err(), "{p}");
    }
    assert_eq!(as_gnu(r"\(a\|b\)\+\d?", false).as_deref(), Ok(r"\(a\|b\)\+d?"));
}
