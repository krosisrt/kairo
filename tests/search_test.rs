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
