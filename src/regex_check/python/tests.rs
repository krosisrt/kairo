use super::*;
use crate::regex_check::RawOutcome;
use serde_json::Value;

fn flags(f: &str) -> Flags {
    Flags { i: f.contains('i'), m: f.contains('m'), s: f.contains('s'), x: f.contains('x'), u: false }
}

fn spans(out: &RawOutcome) -> Vec<(usize, usize)> {
    match out {
        RawOutcome::Ok(raw, _) => raw.matches.iter().map(|m| (m.start, m.end)).collect(),
        _ => panic!("not matched"),
    }
}

fn rejected(pattern: &str) -> (String, Option<usize>) {
    match run_unguarded(pattern, Flags::default(), "", None, 5.0) {
        RawOutcome::Rejected { message, at, .. } => (message, at),
        _ => panic!("{pattern:?} was accepted"),
    }
}

#[test]
fn codes_are_the_matchers() {
    use sre::{SreAtCode, SreCatCode, SreOpcode};
    assert_eq!(sre::SRE_MAGIC, 20230612);
    assert_eq!(constants::RANGE_UNI_IGNORE, SreOpcode::RANGE_UNI_IGNORE as u32);
    assert_eq!(constants::POSSESSIVE_REPEAT_ONE, SreOpcode::POSSESSIVE_REPEAT_ONE as u32);
    assert_eq!(constants::GROUPREF_UNI_IGNORE, SreOpcode::GROUPREF_UNI_IGNORE as u32);
    assert_eq!(constants::INFO, SreOpcode::INFO as u32);
    assert_eq!(constants::AT_UNI_NON_BOUNDARY, SreAtCode::UNI_NON_BOUNDARY as u32);
    assert_eq!(constants::CATEGORY_WORD + constants::CH_UNICODE_OFFSET, SreCatCode::UNI_WORD as u32);
    assert_eq!(constants::MAXREPEAT, sre::MAXREPEAT as u64);
    assert_eq!(constants::MAXGROUPS, sre::MAXGROUPS as u64);
}

#[test]
fn errors_are_cpythons() {
    assert_eq!(rejected(r"(?<id>\d+)"), ("unknown extension ?<i at position 1".into(), Some(1)));
    assert_eq!(rejected("a{3,2}"), ("min repeat greater than max repeat at position 2".into(), Some(2)));
    assert_eq!(rejected("(?<=a+)b"), ("look-behind requires fixed-width pattern".into(), None));
    assert_eq!(rejected("a\n(b"), ("missing ), unterminated subpattern at position 2 (line 2, column 1)".into(), Some(2)));
    assert_eq!(rejected(r"\N{NOPE}"), ("undefined character name 'NOPE' at position 0".into(), Some(0)));
}

#[test]
fn ignorecase_follows_casefix() {
    let ok = |p: &str, t: &str| spans(&run_unguarded(p, flags("i"), t, None, 5.0)).len();
    assert_eq!(ok("s", "sSſ"), 3);
    assert_eq!(ok("[a-z]", "\u{212a}"), 1); // KELVIN SIGN
    assert_eq!(ok("(?a)[a-z]", "\u{212a}"), 0);
    // CPython's upper() of ß is the first letter of "SS": ß is cased.
    assert_eq!(ok("ß", "\u{1e9e}"), 1);
    assert_eq!(ok("σ", "ΣσςX"), 3);
}

#[test]
fn non_boundary_on_empty_text_is_313s() {
    // 3.14 lets \B match an empty string; 3.13 doesn't (sre/ follows 3.13).
    assert_eq!(spans(&run_unguarded(r"\B", Flags::default(), "", None, 5.0)), vec![]);
    assert_eq!(spans(&run_unguarded(r"\B", Flags::default(), "ab", None, 5.0)), vec![(1, 1)]);
}

#[test]
fn matcher_fixes_hold() {
    let m = |p: &str, t: &str| match run_unguarded(p, Flags::default(), t, None, 5.0) {
        RawOutcome::Ok(raw, _) => raw.matches.iter().map(|m| (m.start, m.end, m.groups.clone())).collect::<Vec<_>>(),
        _ => panic!(),
    };
    // Ended only after memory ran out with the crate's MIN_UNTIL.
    assert_eq!(m(r"([\d_]*)*?(?:\w[a-z])", "_ "), vec![]);
    assert_eq!(m(r"([\d_]*)*?(?:\w[a-z])", "x_ab"), vec![(1, 3, vec![None])]);
    // MIN_UNTIL of an outer repeat reached from an inner repeat's tail.
    assert_eq!(m(r"(?:(?:a|b)*x)*?y", "abxaxy"), vec![(0, 6, vec![])]);
    // MAX_UNTIL's count after a failed tail.
    assert_eq!(m(r"([^b]{,2}?){1,3}", "-"), vec![(0, 0, vec![Some((0, 0))]), (0, 1, vec![Some((1, 1))]), (1, 1, vec![Some((1, 1))])]);
}

#[test]
fn replacements_and_their_errors() {
    let rep = |p: &str, r: &str, t: &str| match run_unguarded(p, Flags::default(), t, Some(r), 5.0) {
        RawOutcome::Ok(raw, _) => raw.replaced.unwrap(),
        _ => panic!(),
    };
    assert_eq!(rep(r"(\d+)-(\d+)", r"\2/\g<1>", "a 1-2 b"), "a 2/1 b");
    assert_eq!(rep("x*", "-", "abxd"), "-a-b--d-");
    assert_eq!(rep("a", r"\q", "a"), "(the replacement failed: bad escape \\q at position 0)");
    assert_eq!(rep("a", r"\g<x>", "a"), "(the replacement failed: unknown group name 'x')");
}

#[test]
fn one_search_at_a_time() {
    let _one = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    RUNNING.store(true, Ordering::SeqCst);
    let out = run("a", Flags::default(), "a", None, 1.0);
    RUNNING.store(false, Ordering::SeqCst);
    assert!(matches!(out, RawOutcome::Stopped { ref reason, .. } if reason == "the previous Python check is still running"));
    assert!(matches!(run("a", Flags::default(), "a", None, 1.0), RawOutcome::Ok(..)));
}

#[test]
fn deep_nesting_is_a_recursion_error_not_a_crash() {
    let p = format!("{}a{}", "(".repeat(5000), ")".repeat(5000));
    assert_eq!(rejected(&p), ("maximum recursion depth exceeded".into(), None));
}

/// Run each case and compare with what CPython gave; one line per difference.
fn compare(cases: &[Value]) -> Vec<String> {
    let mut failures = Vec::new();
    let trace = std::env::var_os("KAIRO_PY_RE_TRACE").is_some();
    for (n, case) in cases.iter().enumerate() {
        let p = case["p"].as_str().unwrap();
        if trace {
            eprintln!("case #{n}");
        }
        let f = case["f"].as_str().unwrap();
        let t = case["t"].as_str().unwrap();
        let r = case["r"].as_str();
        let got = run_unguarded(p, flags(f), t, r, 30.0);
        let got_json = match &got {
            RawOutcome::Rejected { message, at, .. } => serde_json::json!({"e": [message, at]}),
            RawOutcome::Ok(raw, _) => serde_json::json!({
                "e": null,
                "n": raw.names,
                "m": raw.matches.iter().map(|m| serde_json::json!([m.start, m.end, m.groups.iter().map(|g| g.map(|(a, b)| vec![a, b])).collect::<Vec<_>>()])).collect::<Vec<_>>(),
                "o": raw.replaced,
            }),
            RawOutcome::Stopped { reason, .. } => serde_json::json!({"stopped": reason}),
            RawOutcome::Failed { message, .. } => serde_json::json!({"failed": message}),
            RawOutcome::NotInstalled { .. } => serde_json::json!({"notInstalled": true}),
        };
        let want = if case["e"].is_null() {
            serde_json::json!({"e": null, "n": case["n"], "m": case["m"], "o": case["o"]})
        } else {
            serde_json::json!({"e": case["e"]})
        };
        if got_json != want {
            let cut = |s: String| s.chars().take(400).collect::<String>();
            failures.push(format!(
                "#{n} pattern {} flags {f:?} text {t:?} repl {r:?}\n   want {}\n   got  {}",
                cut(format!("{p:?}")),
                cut(want.to_string()),
                cut(got_json.to_string())
            ));
        }
    }
    for f in failures.iter().take(60) {
        eprintln!("{f}");
    }
    failures
}

/// Every case of fixture/cases.json (made by fixture/gen_cases.py under
/// CPython 3.13.18) gives what CPython gave: the error and its position, or
/// the matches, their groups, the group names and re.sub's result.
#[test]
fn differential_against_cpython() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixture/cases.json")).expect("fixture");
    let failures = compare(&cases);
    assert!(failures.is_empty(), "{} of {} cases differ from CPython", failures.len(), cases.len());
    eprintln!("{} cases agree with CPython 3.13", cases.len());
}

/// A wider sweep: cases made with `gen_cases.py fuzz SEED COUNT`, from the
/// file KAIRO_PY_RE_CASES names.
#[test]
#[ignore]
fn differential_sweep() {
    let Ok(path) = std::env::var("KAIRO_PY_RE_CASES") else {
        eprintln!("KAIRO_PY_RE_CASES not set: skipped");
        return;
    };
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path).expect("cases")).expect("json");
    let failures = compare(&cases);
    assert!(failures.is_empty(), "{} of {} cases differ from CPython", failures.len(), cases.len());
    eprintln!("{} cases agree with CPython 3.13", cases.len());
}

/// One pattern from the environment (KAIRO_PY_RE_P, _F, _T), for probing.
#[test]
#[ignore]
fn probe() {
    let (Ok(p), Ok(t)) = (std::env::var("KAIRO_PY_RE_P"), std::env::var("KAIRO_PY_RE_T")) else { return };
    let f = std::env::var("KAIRO_PY_RE_F").unwrap_or_default();
    let c = compile(&p, flags(&f)).map(|c| c.code);
    eprintln!("code {c:?}");
    match run_unguarded(&p, flags(&f), &t, None, 5.0) {
        RawOutcome::Ok(raw, _) => eprintln!("matches {:?}", raw.matches),
        RawOutcome::Rejected { message, .. } => eprintln!("rejected {message}"),
        _ => eprintln!("other"),
    }
}
