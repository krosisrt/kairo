//! Code symbols: outlines per language, occurrences of a name, and the
//! definitions index (schema v6). Fixtures are in tests/symbols/.

use std::io::Write;
use std::path::{Path, PathBuf};

use oculus::config::IndexConfig;
use oculus::symbols::{self, Lang, Live, SymbolKind};
use oculus::{db, indexer};
use tempfile::TempDir;

fn fixture(name: &str) -> (String, String) {
    let path = format!("{}/tests/symbols/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap();
    (path, text)
}

/// "line  kind name", indented two spaces per level, as `oculus symbols` prints.
fn outline(name: &str) -> Vec<String> {
    let (path, text) = fixture(name);
    let lang = Lang::detect(&path, &text).unwrap();
    symbols::symbols(lang, &text)
        .into_iter()
        .map(|s| format!("{} {}{} {}", s.line, "  ".repeat(s.depth as usize), s.kind.as_str(), s.name))
        .collect()
}

const OUTLINES: &[(&str, &[&str])] = &[
    ("Sample.java", &[
        "4 class Greeter",
        "5   constant MAX",
        "6   property name",
        "8   method Greeter",
        "10   method greet",
        "12   enum Mood",
        "14   class Pair",
        "17 interface Named",
        "18   method greet",
    ]),
    ("sample.c", &[
        "2 macro MAX",
        "3 macro SQUARE",
        "6 struct point",
        "7 type point_t",
        "8 enum mood",
        "10 function greet",
        "12 function greet",
        "16 function make_name",
        "18 function main",
    ]),
    ("sample.cpp", &[
        "3 module demo",
        "5   class Greeter",
        "8     method greet",
        "9     method count",
        "15   method Greeter",
        "17   method greet",
        "21   struct Point",
        "25 function main",
    ]),
    ("sample.go", &[
        "6 constant Limit",
        "8 variable defaultName",
        "10 struct Greeter",
        "14 interface Namer",
        "18 type ID",
        "20 method Greet",
        "24 function greetAll",
    ]),
    ("sample.js", &[
        "2 constant LIMIT",
        "4 class Greeter",
        "5   property #secret",
        "6   method constructor",
        "7   method greet",
        "10 function greetAll",
        "14 function shout",
        "16 function helper",
    ]),
    ("sample.php", &[
        "3 module Demo",
        "5 constant MAX",
        "7 interface Named",
        "7   method greet",
        "9 interface Loud",
        "9   method shout",
        "11 class Greeter",
        "13   property name",
        "15   method __construct",
        "17   method greet",
        "20 function greet_all",
    ]),
    ("sample.py", &[
        "4 constant MAX_RETRIES",
        "5 variable default_name",
        "9 dataclass Point",
        "13   method norm",
        "17 class Greeter",
        "18   method __init__",
        "21   method greet",
        "26   method helper",
        "27     function inner",
        "32 function greet_all",
    ]),
    ("sample.rb", &[
        "2 constant MAX",
        "4 module Demo",
        "5   class Greeter",
        "6     method initialize",
        "10     method greet",
        "14     method build",
        "20 function greet_all",
    ]),
    ("sample.rs", &[
        "4 constant MAX",
        "5 constant NAME",
        "7 struct Greeter",
        "11 enum Mood",
        "13 interface Greet",
        "14   method greet",
        "15   method twice",
        "18 impl Greet for Greeter",
        "19   method greet",
        "24 impl fmt::Display for Greeter",
        "25   method fmt",
        "30 type Alias",
        "32 module inner",
        "33   function helper",
        "36 macro greet_macro",
        "38 function main",
    ]),
    ("sample.sh", &[
        "3 constant NAME",
        "4 constant LIMIT",
        "6 function greet",
        "10 function greet_all",
    ]),
    ("sample.ts", &[
        "2 interface Named",
        "3   property name",
        "4   method greet",
        "7 type Id",
        "9 enum Color",
        "11 constant LIMIT",
        "13 class Greeter",
        "14   property name",
        "15   property count",
        "17   method constructor",
        "21   method greet",
        "27 function greetAll",
        "31 function shout",
        "33 module Util",
        "34   function pad",
    ]),];

#[test]
fn outlines_per_language() {
    for (file, expected) in OUTLINES {
        assert_eq!(outline(file), *expected, "{file}");
    }
}

#[test]
fn symbols_carry_containers_and_ranges() {
    let (path, text) = fixture("sample.py");
    let syms = symbols::symbols(Lang::detect(&path, &text).unwrap(), &text);
    let greet = syms.iter().find(|s| s.name == "greet").unwrap();
    assert_eq!(greet.container.as_deref(), Some("Greeter"));
    assert_eq!((greet.line, greet.col), (21, 8));
    assert_eq!((greet.start_line, greet.end_line), (21, 23));
    let point = syms.iter().find(|s| s.name == "Point").unwrap();
    assert_eq!(point.kind, SymbolKind::Dataclass);

    // A Go method belongs to its receiver's type.
    let (path, text) = fixture("sample.go");
    let syms = symbols::symbols(Lang::detect(&path, &text).unwrap(), &text);
    let greet = syms.iter().find(|s| s.name == "Greet").unwrap();
    assert_eq!(greet.container.as_deref(), Some("Greeter"));
}

fn occurrences(file: &str, name: &str) -> Vec<(u32, bool)> {
    let (path, text) = fixture(file);
    symbols::occurrences(Lang::detect(&path, &text).unwrap(), &text, name)
        .into_iter()
        .map(|o| (o.line, o.is_definition))
        .collect()
}

#[test]
fn occurrences_skip_comments_and_strings() {
    // Not the docstring, the comment or the f-string's text.
    assert_eq!(occurrences("sample.py", "greet"), vec![(21, true), (33, false)]);
    assert_eq!(
        occurrences("sample.rs", "greet"),
        vec![(14, true), (15, false), (15, false), (19, true), (26, false), (40, false)]
    );
    // A variable inside a string is code: "greet $NAME".
    assert_eq!(occurrences("sample.sh", "NAME"), vec![(3, true), (7, false)]);
    // And so is an interpolation: `hello ${this.name}`.
    assert_eq!(occurrences("sample.ts", "name").iter().filter(|o| o.0 == 23).count(), 1);
    assert_eq!(occurrences("sample.php", "greet").len(), 4);
}

#[test]
fn occurrences_report_utf16_columns() {
    let text = "é = 1\nprint(é, \"é\")\n";
    let found = symbols::occurrences(Lang::Python, text, "é");
    let cols: Vec<(u32, u32, u32)> = found.iter().map(|o| (o.line, o.col, o.len)).collect();
    assert_eq!(cols, vec![(1, 0, 1), (2, 6, 1)]);
    let line = "x = 1  # 𝄞\nfoo(x)\n";
    let found = symbols::occurrences(Lang::Python, &format!("𝄞 = 0\n{line}"), "x");
    assert!(found.iter().all(|o| !o.line_text.is_empty()));
}

// ── The index ────────────────────────────────────────────────────────────────

fn test_db() -> (tempfile::NamedTempFile, rusqlite::Connection) {
    let f = tempfile::NamedTempFile::new().unwrap();
    let conn = db::open(f.path()).unwrap();
    (f, conn)
}

fn write(path: &Path, content: &str) -> PathBuf {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::File::create(path).unwrap().write_all(content.as_bytes()).unwrap();
    path.to_path_buf()
}

fn code_config() -> IndexConfig {
    IndexConfig {
        allowed_extensions: ["py", "ts", "js", "md"].iter().map(|s| s.to_string()).collect(),
        ..IndexConfig::default()
    }
}

fn root() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().canonicalize().unwrap();
    (dir, path)
}

fn defs(conn: &rusqlite::Connection, name: &str, from: &Path) -> Vec<String> {
    symbols::find_definitions(conn, name, &from.to_string_lossy(), None)
        .unwrap()
        .into_iter()
        .map(|d| format!("{}:{}", Path::new(&d.path).file_name().unwrap().to_string_lossy(), d.line))
        .collect()
}

#[test]
fn indexing_records_definitions_and_follows_changes() {
    let (_d, dir) = root();
    let a = write(&dir.join("pkg/a.py"), "def load():\n    pass\n\nclass Store:\n    def load(self):\n        pass\n");
    let b = write(&dir.join("b.py"), "def load():\n    return 1\n");
    write(&dir.join("notes.md"), "def load(): not code\n");
    let (_db, mut conn) = test_db();
    let cfg = code_config();
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();

    // Same file first, then its directory, then elsewhere; a function before a method.
    assert_eq!(defs(&conn, "load", &a), vec!["a.py:1", "a.py:5", "b.py:1"]);
    assert_eq!(defs(&conn, "load", &b), vec!["b.py:1", "a.py:1", "a.py:5"]);
    // Exact case only.
    assert!(defs(&conn, "Load", &a).is_empty());
    // Other languages don't count.
    assert!(defs(&conn, "load", &dir.join("x.ts")).is_empty());

    // An edit replaces the file's definitions; a removal drops them. (A
    // different size, so the change is seen whatever the mtime resolution.)
    write(&b, "def save():\n    return 12\n");
    indexer::index_paths(&mut conn, std::slice::from_ref(&dir), std::slice::from_ref(&b), &cfg).unwrap();
    assert_eq!(defs(&conn, "load", &b), vec!["a.py:1", "a.py:5"]);
    assert_eq!(defs(&conn, "save", &b), vec!["b.py:1"]);
    std::fs::remove_file(&a).unwrap();
    indexer::index_paths(&mut conn, std::slice::from_ref(&dir), std::slice::from_ref(&a), &cfg).unwrap();
    assert!(defs(&conn, "load", &b).is_empty());
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM symbols", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1);
}

#[test]
fn the_live_buffer_supersedes_the_index() {
    let (_d, dir) = root();
    let a = write(&dir.join("a.py"), "def old_name():\n    pass\n");
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &code_config()).unwrap();
    let path = a.to_string_lossy().to_string();
    let live = Live { path: &path, text: "\n\ndef new_name():\n    old_name()\n" };

    let found = symbols::find_definitions(&conn, "new_name", &path, Some(live)).unwrap();
    assert_eq!(found.iter().map(|d| d.line).collect::<Vec<_>>(), vec![3]);
    assert!(symbols::find_definitions(&conn, "old_name", &path, Some(live)).unwrap().is_empty());

    let refs = symbols::find_references(&conn, "old_name", &path, Some(live), &|| false).unwrap();
    assert_eq!(refs.total, 1);
    assert_eq!(refs.files[0].occurrences[0].line, 4);
}

#[test]
fn references_span_files_of_one_language_family() {
    let (_d, dir) = root();
    write(&dir.join("a.ts"), "export function fetchUser(id: string) { return id; }\n");
    write(&dir.join("b.js"), "// fetchUser is mentioned here\nconst u = fetchUser(\"fetchUser\");\n");
    write(&dir.join("c.py"), "fetchUser = 1\n");
    write(&dir.join("d.md"), "fetchUser in prose\n");
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &code_config()).unwrap();

    let from = dir.join("a.ts").to_string_lossy().to_string();
    let refs = symbols::find_references(&conn, "fetchUser", &from, None, &|| false).unwrap();
    let got: Vec<(String, u32, bool)> = refs
        .files
        .iter()
        .flat_map(|f| {
            let name = Path::new(&f.path).file_name().unwrap().to_string_lossy().to_string();
            f.occurrences.iter().map(move |o| (name.clone(), o.line, o.is_definition))
        })
        .collect();
    assert_eq!(got, vec![("a.ts".into(), 1, true), ("b.js".into(), 2, false)]);
    assert!(!refs.truncated);
}

#[test]
fn scripts_without_an_ending_count_by_their_first_line() {
    let (_d, dir) = root();
    write(&dir.join("deploy"), "#!/usr/bin/env python3\ndef fetch_user(id):\n    return id\n");
    write(&dir.join("notes"), "fetch_user in prose\n");
    write(&dir.join("run.py"), "fetch_user(1)\n");
    let (_db, mut conn) = test_db();
    let cfg = IndexConfig { index_extensionless: true, ..code_config() };
    indexer::index_folder(&mut conn, &dir, &cfg).unwrap();
    let from = dir.join("run.py").to_string_lossy().to_string();
    let names = |paths: Vec<String>| paths.iter().map(|p| Path::new(p).file_name().unwrap().to_string_lossy().to_string()).collect::<Vec<_>>();
    let defs = symbols::find_definitions(&conn, "fetch_user", &from, None).unwrap();
    assert_eq!(names(defs.into_iter().map(|d| d.path).collect()), ["deploy"]);
    let refs = symbols::find_references(&conn, "fetch_user", &from, None, &|| false).unwrap();
    assert_eq!(names(refs.files.into_iter().map(|f| f.path).collect()), ["deploy", "run.py"]);
}

#[test]
fn workspace_symbols_rank_whole_names_then_prefixes() {
    let (_d, dir) = root();
    write(
        &dir.join("a.py"),
        "class Parser:\n    pass\n\ndef parse():\n    pass\n\ndef parse_args():\n    pass\n\ndef reparse():\n    pass\n",
    );
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &code_config()).unwrap();
    let names: Vec<String> =
        symbols::workspace_symbols(&conn, "parse", 10).unwrap().into_iter().map(|d| d.name).collect();
    assert_eq!(names, vec!["parse", "Parser", "parse_args", "reparse"]);
}

#[test]
fn an_upgraded_database_fills_its_definitions_index() {
    let (_d, dir) = root();
    write(&dir.join("a.py"), "def alpha():\n    pass\n");
    let (_db, mut conn) = test_db();
    indexer::index_folder(&mut conn, &dir, &code_config()).unwrap();
    // As a v5 database arrives: files and text, no symbols.
    conn.execute("DELETE FROM symbols", []).unwrap();
    db::set_symbol_index_ready(&conn, false).unwrap();
    assert!(defs(&conn, "alpha", &dir.join("a.py")).is_empty());

    indexer::build_symbol_index(&mut conn, &mut |_, _| {}).unwrap();
    assert!(db::symbol_index_ready(&conn));
    assert_eq!(defs(&conn, "alpha", &dir.join("a.py")), vec!["a.py:1"]);
}
