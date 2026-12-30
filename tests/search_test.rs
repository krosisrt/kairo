//! The search rule end to end: index files, search them through the substring
//! index, check what comes back.

use std::io::Write;
use std::path::{Path, PathBuf};

use oculus::search::{self, SearchOptions};
use oculus::{config::IndexConfig, db, indexer};
use tempfile::TempDir;

fn write(path: &Path, content: &str) -> PathBuf {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::File::create(path).unwrap().write_all(content.as_bytes()).unwrap();
    path.to_path_buf()
}

fn setup(files: &[(&str, &str)]) -> (TempDir, tempfile::NamedTempFile, rusqlite::Connection) {
    let dir = TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (name, text) in files {
        write(&root.join(name), text);
    }
    let f = tempfile::NamedTempFile::new().unwrap();
    let mut conn = db::open(f.path()).unwrap();
    // A new database: the substring index fills as files are written.
    indexer::build_substring_index(&mut conn, &mut |_, _| {}).unwrap();
    indexer::index_folder(&mut conn, &root, &IndexConfig::default()).unwrap();
    (dir, f, conn)
}

fn found(conn: &rusqlite::Connection, q: &str, opts: SearchOptions) -> Vec<String> {
    let out = search::search_with(conn, q, &opts, &IndexConfig::default(), &|| false).unwrap();
    let mut names: Vec<String> = out
        .results
        .into_iter()
        .filter(|r| matches!(r.source, search::ResultSource::Fts))
        .map(|r| Path::new(&r.path).file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

const D: SearchOptions = SearchOptions { match_case: false, whole_word: false, regex: false };

#[test]
fn fragments_inside_words_are_found() {
    let (_d, _f, conn) = setup(&[
        ("battor.txt", "import serial\nfrom serial.tools import list_ports\n"),
        ("other.md", "nothing to see"),
    ]);
    assert!(db::substring_index_ready(&conn));
    assert_eq!(found(&conn, "erial.tools", D), vec!["battor.txt"]);
    assert_eq!(found(&conn, "ERIAL", D), vec!["battor.txt"]);
}

#[test]
fn punctuation_phrases_and_short_terms() {
    let (_d, _f, conn) = setup(&[
        ("a.txt", "contact user@example.com about foo(bar)\nconnection refused by peer"),
        ("b.txt", "refused, by the way; let's go"),
        ("c.txt", "an algorithm"),
    ]);
    assert_eq!(found(&conn, "user@example.com", D), vec!["a.txt"]);
    assert_eq!(found(&conn, "foo(bar)", D), vec!["a.txt"]);
    assert_eq!(found(&conn, "\"refused by\"", D), vec!["a.txt"]);
    assert_eq!(found(&conn, "refused by", D), vec!["a.txt", "b.txt"]);
    // One or two characters: start of a word only.
    assert_eq!(found(&conn, "go", D), vec!["b.txt"]);
}

#[test]
fn options_case_word_regex() {
    let (_d, _f, conn) = setup(&[
        ("a.log", "Error 500 in the catalog\n"),
        ("b.log", "error log rotated\n"),
    ]);
    assert_eq!(found(&conn, "Error", SearchOptions { match_case: true, ..D }), vec!["a.log"]);
    assert_eq!(found(&conn, "log", SearchOptions { whole_word: true, ..D }), vec!["b.log"]);
    assert_eq!(found(&conn, r"error\s+\d+", SearchOptions { regex: true, ..D }), vec!["a.log"]);
    assert!(search::search_with(&conn, "(bad", &SearchOptions { regex: true, ..D }, &IndexConfig::default(), &|| false)
        .is_err());
}

#[test]
fn results_carry_the_hit_line_and_its_marks() {
    let (_d, _f, conn) = setup(&[("a.md", "one\ntwo\nthree has the needle here\nfour")]);
    let out = search::search_with(&conn, "needle", &D, &IndexConfig::default(), &|| false).unwrap();
    let r = out.results.iter().find(|r| matches!(r.source, search::ResultSource::Fts)).unwrap();
    assert_eq!(r.line, Some(3));
    assert!(!r.snippet.contains(">>>"));
    let [s, e] = r.highlights[0];
    assert_eq!(&r.snippet[s as usize..e as usize], "needle");
}

#[test]
fn many_matches_are_capped_and_marked_truncated() {
    let files: Vec<(String, String)> = (0..230).map(|i| (format!("f{i:03}.md"), "common word".to_string())).collect();
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let (_d, _f, conn) = setup(&refs);
    let out = search::search_with(&conn, "common", &D, &IndexConfig::default(), &|| false).unwrap();
    let content = out.results.iter().filter(|r| matches!(r.source, search::ResultSource::Fts)).count();
    assert_eq!(content, 200);
    assert!(out.truncated);
}

#[test]
fn labels_are_taken_out_of_a_query() {
    let split = |q: &str| {
        let (names, rest) = search::split_labels(q);
        (names.join("|"), rest)
    };
    for (query, names, rest) in LABEL_QUERIES {
        assert_eq!(split(query), (names.to_string(), rest.to_string()), "{query}");
    }
}

/// The same as in ui/src/lib/labels.test.ts: the window splits a query as the search does.
const LABEL_QUERIES: &[(&str, &str, &str)] = &[
    ("label:runbook", "runbook", ""),
    ("LABEL:Runbook disk  full", "Runbook", "disk full"),
    ("disk label:\"two words\" full", "two words", "disk full"),
    ("label:a label:b x", "a|b", "x"),
    ("\"label:a\" x", "", "\"label:a\" x"),
    ("\"an open label:a", "", "\"an open label:a"),
    ("mylabel:a", "", "mylabel:a"),
    ("label: x", "", "label: x"),
    ("label:\"half", "half", ""),
    ("label:\u{e9}t\u{e9} \u{e9}", "\u{e9}t\u{e9}", "\u{e9}"),
    ("labe\u{e9}l", "", "labe\u{e9}l"),
];

#[test]
fn a_search_narrowed_to_files() {
    let many: Vec<(String, String)> = (0..260).map(|i| (format!("n{i}.md"), "disk disk disk full".to_string())).collect();
    let mut files: Vec<(&str, &str)> = many.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    // Ranked last of all: it has the word once, in a long text.
    let long = format!("disk {}", "word ".repeat(20_000));
    files.push(("last.md", &long));
    files.push(("disk.png.md", "nothing of it"));
    let (d, _f, conn) = setup(&files);
    let root = d.path().canonicalize().unwrap();
    let at = |n: &str| root.join(n).to_string_lossy().into_owned();
    let only: std::collections::HashSet<String> = ["last.md", "disk.png.md", "n3.md", "not-indexed.md"].map(at).into();
    let run = |q: &str| {
        let out = search::search_in(&conn, q, &D, Some(&only), &IndexConfig::default(), &|| false).unwrap();
        let mut names: Vec<String> = out.results.iter().map(|r| Path::new(&r.path).file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        (names, out.truncated)
    };
    // The filter comes before the limit of 200 files, not after it.
    assert!(!found(&conn, "disk", D).contains(&"last.md".to_string()));
    assert_eq!(run("disk"), (vec!["disk.png.md".into(), "last.md".into(), "n3.md".into()], false));
    assert_eq!(run("full"), (vec!["n3.md".into()], false));
    // No words: the files themselves, of the indexed ones.
    assert_eq!(run(""), (vec!["disk.png.md".into(), "last.md".into(), "n3.md".into()], false));

    // Find All looks at the same files.
    struct Names(Vec<String>);
    impl oculus::find::Sink for Names {
        fn file(&mut self, f: oculus::find::FileHits) {
            self.0.push(Path::new(&f.path).file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    let req = oculus::find::FindRequest { query: "disk".into(), only: Some(std::sync::Arc::new(only.clone())), ..Default::default() };
    let mut sink = Names(Vec::new());
    oculus::find::find_indexed(&conn, &req, &[root.to_string_lossy().into_owned()], &IndexConfig::default(), &|| false, &mut sink).unwrap();
    sink.0.sort();
    assert_eq!(sink.0, ["last.md", "n3.md"]);
}
