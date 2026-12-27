//! Code symbols, from tree-sitter: a file's outline, the definitions index
//! (schema v6), and where a name occurs.
//!
//! Tree-sitter is syntactic. It knows `foo` is a function defined here and
//! that `foo` over there is an identifier, not which `foo` that identifier
//! means. So everything here is by name, grouped by file, with definitions
//! marked; exact resolution would take a language server.
//!
//! Each language has a definitions-only query in `queries/` (the grammars' own
//! tags queries also match references, which would cost indexing time for
//! nothing). Captures: `@name`, `@definition.<kind>`, and `@container` where
//! a definition's owner isn't the node around it (a Go method's receiver).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::Result;
use rayon::prelude::*;
use rusqlite::{params, Connection};
use serde::Serialize;
use tree_sitter::{Language, Node, ParseOptions, ParseState, Parser, Query, QueryCursor, StreamingIterator, Tree};

/// Files larger than this are left out of the definitions index (and so out
/// of go to definition and workspace symbols, not out of their own outline).
/// Source files that big are nearly always generated (bindings, tables), and
/// parsing them costs indexing more time and memory than the rest together.
pub const INDEX_MAX_BYTES: usize = 512 * 1024;
/// A parse running longer than this is abandoned: a pathological file.
const PARSE_BUDGET: Duration = Duration::from_secs(2);
/// Most occurrences `find_references` returns.
pub const MAX_OCCURRENCES: usize = 2000;
/// Most matches `find_definitions` and `workspace_symbols` return.
const MAX_DEFINITIONS: usize = 500;
/// Longest line text sent with an occurrence; longer lines are cut around it.
const LINE_TEXT_MAX: usize = 400;

// ── Languages ───────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Python,
    JavaScript,
    TypeScript,
    Tsx,
    Rust,
    Go,
    Java,
    C,
    Cpp,
    Ruby,
    Php,
    Bash,
}

const LANG_COUNT: usize = 12;

impl Lang {
    pub const ALL: [Lang; LANG_COUNT] = [
        Lang::Python, Lang::JavaScript, Lang::TypeScript, Lang::Tsx, Lang::Rust, Lang::Go, Lang::Java,
        Lang::C, Lang::Cpp, Lang::Ruby, Lang::Php, Lang::Bash,
    ];

    /// By file name: the extension, or a few well-known names.
    pub fn from_path(path: &str) -> Option<Lang> {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        if matches!(name, "Rakefile" | "Gemfile" | "Guardfile" | "Podfile" | "Vagrantfile" | "Fastfile") {
            return Some(Lang::Ruby);
        }
        let (_, ext) = name.rsplit_once('.')?;
        Some(match ext.to_ascii_lowercase().as_str() {
            "py" | "pyi" | "pyw" => Lang::Python,
            "js" | "mjs" | "cjs" | "jsx" => Lang::JavaScript,
            "ts" | "mts" | "cts" => Lang::TypeScript,
            "tsx" => Lang::Tsx,
            "rs" => Lang::Rust,
            "go" => Lang::Go,
            "java" => Lang::Java,
            "c" => Lang::C,
            // Headers too: the C++ grammar reads C headers, not the reverse.
            "h" | "hh" | "hpp" | "hxx" | "cc" | "cpp" | "cxx" | "c++" | "ino" => Lang::Cpp,
            "rb" | "rake" | "gemspec" => Lang::Ruby,
            "php" | "phtml" => Lang::Php,
            "sh" | "bash" | "zsh" | "ksh" => Lang::Bash,
            _ => return None,
        })
    }

    /// By the first line: `#!/usr/bin/env python3` and the like.
    pub fn from_shebang(text: &str) -> Option<Lang> {
        let rest = text.lines().next()?.strip_prefix("#!")?;
        let mut words = rest.split_whitespace();
        let mut program = words.next()?.rsplit('/').next()?;
        if program == "env" {
            program = words.find(|w| !w.starts_with('-'))?;
        }
        Some(match program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.') {
            "python" => Lang::Python,
            "node" | "deno" | "bun" => Lang::JavaScript,
            "ruby" => Lang::Ruby,
            "php" => Lang::Php,
            "sh" | "bash" | "zsh" | "ksh" | "dash" => Lang::Bash,
            _ => return None,
        })
    }

    pub fn detect(path: &str, text: &str) -> Option<Lang> {
        Lang::from_path(path).or_else(|| Lang::from_shebang(text))
    }

    /// Languages whose files refer to each other's names share a family.
    pub fn family(self) -> Lang {
        match self {
            Lang::TypeScript | Lang::Tsx => Lang::JavaScript,
            Lang::Cpp => Lang::C,
            other => other,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::Python => "python",
            Lang::JavaScript => "javascript",
            Lang::TypeScript => "typescript",
            Lang::Tsx => "tsx",
            Lang::Rust => "rust",
            Lang::Go => "go",
            Lang::Java => "java",
            Lang::C => "c",
            Lang::Cpp => "cpp",
            Lang::Ruby => "ruby",
            Lang::Php => "php",
            Lang::Bash => "bash",
        }
    }

    fn language(self) -> Language {
        match self {
            Lang::Python => tree_sitter_python::LANGUAGE.into(),
            Lang::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Lang::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Lang::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Lang::Rust => tree_sitter_rust::LANGUAGE.into(),
            Lang::Go => tree_sitter_go::LANGUAGE.into(),
            Lang::Java => tree_sitter_java::LANGUAGE.into(),
            Lang::C => tree_sitter_c::LANGUAGE.into(),
            Lang::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Lang::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            Lang::Php => tree_sitter_php::LANGUAGE_PHP.into(),
            Lang::Bash => tree_sitter_bash::LANGUAGE.into(),
        }
    }

    fn query_source(self) -> &'static str {
        match self {
            Lang::Python => include_str!("queries/python.scm"),
            Lang::JavaScript => include_str!("queries/javascript.scm"),
            Lang::TypeScript | Lang::Tsx => include_str!("queries/typescript.scm"),
            Lang::Rust => include_str!("queries/rust.scm"),
            Lang::Go => include_str!("queries/go.scm"),
            Lang::Java => include_str!("queries/java.scm"),
            Lang::C => include_str!("queries/c.scm"),
            Lang::Cpp => include_str!("queries/cpp.scm"),
            Lang::Ruby => include_str!("queries/ruby.scm"),
            Lang::Php => include_str!("queries/php.scm"),
            Lang::Bash => include_str!("queries/bash.scm"),
        }
    }
}

// ── Symbols ─────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SymbolKind {
    Function,
    Method,
    Class,
    Dataclass,
    Struct,
    Enum,
    Interface,
    Type,
    Module,
    Macro,
    /// An `impl` block: in the outline, not a definition.
    Impl,
    Constant,
    Variable,
    Property,
}

impl SymbolKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SymbolKind::Function => "function",
            SymbolKind::Method => "method",
            SymbolKind::Class => "class",
            SymbolKind::Dataclass => "dataclass",
            SymbolKind::Struct => "struct",
            SymbolKind::Enum => "enum",
            SymbolKind::Interface => "interface",
            SymbolKind::Type => "type",
            SymbolKind::Module => "module",
            SymbolKind::Macro => "macro",
            SymbolKind::Impl => "impl",
            SymbolKind::Constant => "constant",
            SymbolKind::Variable => "variable",
            SymbolKind::Property => "property",
        }
    }

    pub fn parse(s: &str) -> Option<SymbolKind> {
        Some(match s {
            "function" => SymbolKind::Function,
            "method" => SymbolKind::Method,
            "class" => SymbolKind::Class,
            "dataclass" => SymbolKind::Dataclass,
            "struct" => SymbolKind::Struct,
            "enum" => SymbolKind::Enum,
            "interface" => SymbolKind::Interface,
            "type" => SymbolKind::Type,
            "module" => SymbolKind::Module,
            "macro" => SymbolKind::Macro,
            "impl" => SymbolKind::Impl,
            "constant" => SymbolKind::Constant,
            "variable" => SymbolKind::Variable,
            "property" => SymbolKind::Property,
            _ => return None,
        })
    }

    /// When two patterns match the same name (a Rust method is also a
    /// function, a JS `const f = () => …` also a variable), the more specific wins.
    fn specificity(self) -> u8 {
        match self {
            SymbolKind::Variable => 0,
            SymbolKind::Function | SymbolKind::Class | SymbolKind::Property | SymbolKind::Type => 1,
            _ => 2,
        }
    }

    /// A function directly inside one of these is a method.
    fn holds_methods(self) -> bool {
        matches!(
            self,
            SymbolKind::Class
                | SymbolKind::Dataclass
                | SymbolKind::Struct
                | SymbolKind::Enum
                | SymbolKind::Interface
                | SymbolKind::Impl
        )
    }

    /// Ranking for pickers: types and callables before variables.
    fn rank(self) -> u8 {
        match self {
            SymbolKind::Class | SymbolKind::Dataclass | SymbolKind::Struct | SymbolKind::Enum
            | SymbolKind::Interface | SymbolKind::Type => 0,
            SymbolKind::Function | SymbolKind::Method | SymbolKind::Macro | SymbolKind::Module => 1,
            SymbolKind::Constant => 2,
            _ => 3,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    /// Line of the name, from 1.
    pub line: u32,
    /// Column of the name in UTF-16 units (the editor's), from 0.
    pub col: u32,
    /// First and last lines of the whole definition, from 1.
    pub start_line: u32,
    pub end_line: u32,
    /// The enclosing (or owning) symbol's name.
    pub container: Option<String>,
    /// Nesting depth in the outline, from 0.
    pub depth: u32,
}

/// A language's compiled query and what its captures mean.
struct Defs {
    query: Query,
    name: u32,
    container: Option<u32>,
    /// By capture index: the kind a `@definition.<kind>` capture stands for.
    kinds: Vec<Option<SymbolKind>>,
}

static QUERIES: [OnceLock<Option<Defs>>; LANG_COUNT] = [const { OnceLock::new() }; LANG_COUNT];

fn defs(lang: Lang) -> Option<&'static Defs> {
    QUERIES[lang as usize]
        .get_or_init(|| match Query::new(&lang.language(), lang.query_source()) {
            Ok(query) => {
                let names = query.capture_names();
                let kinds = names
                    .iter()
                    .map(|n| n.strip_prefix("definition.").and_then(SymbolKind::parse))
                    .collect();
                Some(Defs {
                    name: query.capture_index_for_name("name")?,
                    container: query.capture_index_for_name("container"),
                    kinds,
                    query,
                })
            }
            Err(e) => {
                say_err!("symbols: the {} query doesn't compile: {e}", lang.name());
                None
            }
        })
        .as_ref()
}

thread_local! {
    // A parser and a query cursor per thread: indexing runs on rayon's threads.
    static PARSER: RefCell<Parser> = RefCell::new(Parser::new());
    static CURSOR: RefCell<QueryCursor> = RefCell::new(QueryCursor::new());
}

pub fn parse(lang: Lang, text: &str) -> Option<Tree> {
    PARSER.with(|cell| {
        let mut parser = cell.borrow_mut();
        parser.set_language(&lang.language()).ok()?;
        let deadline = Instant::now() + PARSE_BUDGET;
        let mut over_time = |_: &ParseState| {
            if Instant::now() > deadline { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        };
        let bytes = text.as_bytes();
        let tree = parser.parse_with_options(
            &mut |i, _| bytes.get(i..).unwrap_or_default(),
            None,
            Some(ParseOptions::new().progress_callback(&mut over_time)),
        );
        if tree.is_none() {
            // An abandoned parse would otherwise resume on the next call.
            parser.reset();
        }
        tree
    })
}

/// A definition as the query found it.
struct Found<'t> {
    node: Node<'t>,
    name: Node<'t>,
    kind: SymbolKind,
    container: Option<Node<'t>>,
}

fn find_definitions_in<'t>(lang: Lang, tree: &'t Tree, text: &str) -> Vec<Found<'t>> {
    let Some(defs) = defs(lang) else { return Vec::new() };
    let mut found: Vec<Found> = Vec::new();
    // Name position → index in `found`: one symbol per name, however many
    // patterns matched it.
    let mut by_name: HashMap<usize, usize> = HashMap::new();
    CURSOR.with(|cell| {
        let mut cursor = cell.borrow_mut();
        let mut matches = cursor.matches(&defs.query, tree.root_node(), text.as_bytes());
        while let Some(m) = matches.next() {
            let (mut def, mut name, mut container) = (None, None, None);
            for cap in m.captures() {
                if cap.index == defs.name {
                    name = Some(cap.node);
                } else if Some(cap.index) == defs.container {
                    container = Some(cap.node);
                } else if let Some(kind) = defs.kinds[cap.index as usize] {
                    def = Some((cap.node, kind));
                }
            }
            let (Some((node, kind)), Some(name)) = (def, name) else { continue };
            let f = Found { node, name, kind, container };
            match by_name.get(&name.start_byte()) {
                Some(&i) => {
                    if kind.specificity() > found[i].kind.specificity() {
                        found[i] = f;
                    }
                }
                None => {
                    by_name.insert(name.start_byte(), found.len());
                    found.push(f);
                }
            }
        }
    });
    found
}

/// The definitions in `text`, in document order, nested.
pub fn symbols(lang: Lang, text: &str) -> Vec<Symbol> {
    match parse(lang, text) {
        Some(tree) => symbols_in(lang, &tree, text),
        None => Vec::new(),
    }
}

fn symbols_in(lang: Lang, tree: &Tree, text: &str) -> Vec<Symbol> {
    let mut found = find_definitions_in(lang, tree, text);
    // Outer before inner: by start, the longer first.
    found.sort_by_key(|f| (f.node.start_byte(), std::cmp::Reverse(f.node.end_byte())));

    let mut out: Vec<Symbol> = Vec::with_capacity(found.len());
    // The symbols still open at this point: (end byte, index in `out`).
    let mut open: Vec<(usize, usize)> = Vec::new();
    for f in found {
        while open.last().is_some_and(|&(end, _)| f.node.start_byte() >= end) {
            open.pop();
        }
        let parent = open.last().map(|&(_, i)| i);
        let mut name = node_text(text, f.name);
        if name.is_empty() {
            continue;
        }
        // `impl Display for Point` is "Display for Point" in the outline.
        if f.kind == SymbolKind::Impl {
            if let Some(tr) = f.node.child_by_field_name("trait") {
                name = format!("{} for {name}", node_text(text, tr));
            }
        }
        let container = f.container.map(|n| node_text(text, n)).or_else(|| parent.map(|p| out[p].name.clone()));

        let mut kind = f.kind;
        let parent_kind = parent.map(|p| out[p].kind);
        if kind == SymbolKind::Function && parent_kind.is_some_and(SymbolKind::holds_methods) {
            kind = SymbolKind::Method;
        }
        if kind == SymbolKind::Method && container.is_none() {
            // A Ruby `def` at the top level, say.
            kind = SymbolKind::Function;
        }
        if lang == Lang::Python && kind == SymbolKind::Class && is_dataclass(text, f.node) {
            kind = SymbolKind::Dataclass;
        }
        if matches!(kind, SymbolKind::Variable | SymbolKind::Property) && is_constant_name(&name) {
            kind = SymbolKind::Constant;
        }

        let (line, col) = position(text, f.name);
        let start = f.node.start_position();
        let end = f.node.end_position();
        // A node that ends at the start of a line (after its newline) ends on the line before.
        let end_line = if end.column == 0 && end.row > start.row { end.row } else { end.row + 1 };
        out.push(Symbol {
            name,
            kind,
            line,
            col,
            start_line: start.row as u32 + 1,
            end_line: end_line as u32,
            container,
            depth: open.len() as u32,
        });
        open.push((f.node.end_byte(), out.len() - 1));
    }
    out
}

/// A node's text on one line (an `impl` header may span several).
fn node_text(text: &str, node: Node) -> String {
    let s = text.get(node.byte_range()).unwrap_or_default();
    if s.contains(char::is_whitespace) {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        s.to_string()
    }
}

/// Line (from 1) and UTF-16 column (from 0) of a node's start.
fn position(text: &str, node: Node) -> (u32, u32) {
    let p = node.start_position();
    let start = node.start_byte();
    let col = text.get(start - p.column..start).map(|s| s.encode_utf16().count()).unwrap_or(p.column);
    (p.row as u32 + 1, col as u32)
}

/// `@dataclass` (or `@dataclasses.dataclass(...)`) on a class.
fn is_dataclass(text: &str, class: Node) -> bool {
    let Some(parent) = class.parent().filter(|p| p.kind() == "decorated_definition") else { return false };
    let mut cursor = parent.walk();
    let found = parent
        .named_children(&mut cursor)
        .filter(|c| c.kind() == "decorator")
        .any(|d| text.get(d.byte_range()).is_some_and(|t| t.contains("dataclass")));
    found
}

/// `MAX_SIZE`, `DEFAULT_TIMEOUT_S`: upper case, with at least one letter.
/// A single letter (`X`) is more likely a field than a constant.
fn is_constant_name(name: &str) -> bool {
    name.chars().count() > 1
        && name.chars().any(|c| c.is_uppercase())
        && !name.chars().any(|c| c.is_lowercase())
}

/// What the definitions index keeps for a file: its symbols, less those that
/// only belong in an outline (an `impl` block doesn't define its type).
pub fn index_symbols(path: &str, text: &str) -> Vec<Symbol> {
    if text.len() > INDEX_MAX_BYTES {
        return Vec::new();
    }
    let Some(lang) = Lang::detect(path, text) else { return Vec::new() };
    let mut symbols = symbols(lang, text);
    symbols.retain(|s| s.kind != SymbolKind::Impl);
    symbols
}

// ── Occurrences ─────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Occurrence {
    /// From 1.
    pub line: u32,
    /// Column of the name in its line, in UTF-16 units (the editor's).
    pub col: u32,
    /// Length of the name in UTF-16 units.
    pub len: u32,
    /// The line, cut around the name if it's very long.
    pub line_text: String,
    /// Where the name is in `line_text`, in UTF-16 units.
    pub text_col: u32,
    pub is_definition: bool,
}

/// Where `name` occurs as code in `text`: identifiers, not words in comments
/// or strings (an interpolation inside a string is code).
pub fn occurrences(lang: Lang, text: &str, name: &str) -> Vec<Occurrence> {
    let hits = word_hits(text, name);
    if hits.is_empty() {
        return Vec::new();
    }
    let Some(tree) = parse(lang, text) else { return Vec::new() };
    let definitions: HashSet<usize> = find_definitions_in(lang, &tree, text)
        .iter()
        .filter(|f| text.get(f.name.byte_range()) == Some(name))
        .map(|f| f.name.start_byte())
        .collect();
    let root = tree.root_node();
    hits.into_iter()
        .filter_map(|start| {
            let end = start + name.len();
            let node = root.descendant_for_byte_range(start, end)?;
            let is_definition = definitions.contains(&start);
            let exact = node.start_byte() == start && node.end_byte() == end;
            // Keywords are anonymous nodes, not names.
            (exact && node.is_named() && is_code(node)).then(|| {
                let p = node.start_position();
                occurrence(text, start, p.column, name, p.row as u32 + 1, is_definition)
            })
        })
        .collect()
}

/// Byte offsets where `name` appears with no identifier character either side.
fn word_hits(text: &str, name: &str) -> Vec<usize> {
    if name.is_empty() {
        return Vec::new();
    }
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    memchr::memmem::find_iter(text.as_bytes(), name.as_bytes())
        // A match of a whole UTF-8 needle starts on a character boundary.
        .filter(|&i| {
            !text[..i].chars().next_back().is_some_and(is_ident)
                && !text[i + name.len()..].chars().next().is_some_and(is_ident)
        })
        .collect()
}

/// Not inside a comment or a string, unless in an interpolation within it.
fn is_code(node: Node) -> bool {
    let mut n = Some(node);
    while let Some(cur) = n {
        let kind = cur.kind();
        if kind.contains("interpolat") || kind.contains("substitution") || kind.contains("expansion") {
            return true;
        }
        if kind.contains("comment") || kind.contains("string") || kind.contains("heredoc") || kind.contains("regex") {
            return false;
        }
        n = cur.parent();
    }
    true
}

fn occurrence(text: &str, start: usize, col_bytes: usize, name: &str, line: u32, is_definition: bool) -> Occurrence {
    let line_start = start - col_bytes;
    let line_end = memchr::memchr(b'\n', &text.as_bytes()[start..]).map_or(text.len(), |i| start + i);
    let full = text[line_start..line_end].trim_end();
    let (cut_from, cut_to) = if full.len() <= LINE_TEXT_MAX {
        (0, full.len())
    } else {
        // Keep some context before the name and the rest after it.
        let from = floor_boundary(full, col_bytes.saturating_sub(LINE_TEXT_MAX / 4));
        let to = floor_boundary(full, (from + LINE_TEXT_MAX).max(col_bytes + name.len()).min(full.len()));
        (from, to)
    };
    let prefix = if cut_from > 0 { "…" } else { "" };
    let line_text = format!("{prefix}{}", &full[cut_from..cut_to]);
    let text_col = prefix.encode_utf16().count() + full[cut_from..col_bytes].encode_utf16().count();
    Occurrence {
        line,
        col: full[..col_bytes].encode_utf16().count() as u32,
        len: name.encode_utf16().count() as u32,
        line_text,
        text_col: text_col as u32,
        is_definition,
    }
}

fn floor_boundary(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

// ── The definitions index ───────────────────────────────────────────────────

/// Replace a file's rows in the definitions index.
pub fn store(conn: &Connection, file_id: i64, symbols: &[Symbol]) -> Result<()> {
    conn.prepare_cached("DELETE FROM symbols WHERE file_id = ?1")?.execute([file_id])?;
    let mut add = conn.prepare_cached(
        "INSERT INTO symbols (file_id, name, kind, line, col, end_line, container)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for s in symbols {
        add.execute(params![file_id, s.name, s.kind.as_str(), s.line, s.col, s.end_line, s.container])?;
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub path: String,
    pub name: String,
    pub kind: SymbolKind,
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub container: Option<String>,
}

/// The document being edited, whose unsaved text supersedes the index's.
#[derive(Clone, Copy)]
pub struct Live<'a> {
    pub path: &'a str,
    pub text: &'a str,
}

/// An indexed file's language, if it is of this family: by its name, or for a name without an ending
/// by its first line.
fn indexed_lang(conn: &Connection, id: i64, path: &str, family: Lang) -> Option<Lang> {
    let bare = || !path.rsplit('/').next().unwrap_or(path).contains('.');
    Lang::from_path(path)
        .or_else(|| bare().then(|| crate::text::stored(conn, id).ok()??.unpack()).flatten().and_then(|t| Lang::from_shebang(&t)))
        .filter(|l| l.family() == family)
}

fn id_of(conn: &Connection, path: &str) -> Option<i64> {
    conn.prepare_cached("SELECT id FROM files WHERE path = ?1").ok()?.query_row([path], |r| r.get(0)).ok()
}

fn definitions_from_live(live: Live, lang: Lang, keep: impl Fn(&Symbol) -> bool) -> Vec<Definition> {
    symbols(lang, live.text)
        .into_iter()
        .filter(|s| s.kind != SymbolKind::Impl && keep(s))
        .map(|s| Definition {
            path: live.path.to_string(),
            name: s.name,
            kind: s.kind,
            line: s.line,
            col: s.col,
            end_line: s.end_line,
            container: s.container,
        })
        .collect()
}

fn read_definitions(conn: &Connection, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Definition>> {
    let mut stmt = conn.prepare_cached(sql)?;
    let rows = stmt.query_map(args, |r| {
        let kind: String = r.get(2)?;
        Ok(Definition {
            path: r.get(0)?,
            name: r.get(1)?,
            kind: SymbolKind::parse(&kind).unwrap_or(SymbolKind::Variable),
            line: r.get(3)?,
            col: r.get(4)?,
            end_line: r.get(5)?,
            container: r.get(6)?,
        })
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

const DEFINITION_COLUMNS: &str =
    "f.path, s.name, s.kind, s.line, s.col, s.end_line, s.container FROM symbols s JOIN files f ON f.id = s.file_id";

/// Where `name` is defined, among files of the same language family as
/// `from` (the file asking): that file first, then its directory, then the rest.
pub fn find_definitions(conn: &Connection, name: &str, from: &str, live: Option<Live>) -> Result<Vec<Definition>> {
    let Some(lang) = live.and_then(|l| Lang::detect(l.path, l.text)).or_else(|| Lang::from_path(from)) else {
        return Ok(Vec::new());
    };
    let family = lang.family();
    // `name` is NOCASE, so `=` finds it through the index; BINARY then holds it to the exact case.
    let mut found = read_definitions(
        conn,
        &format!("SELECT {DEFINITION_COLUMNS} WHERE s.name = ?1 AND s.name = ?1 COLLATE BINARY LIMIT ?2"),
        params![name, (MAX_DEFINITIONS * 4) as i64],
    )?;
    found.retain(|d| live.is_none_or(|l| d.path != l.path) && id_of(conn, &d.path).and_then(|id| indexed_lang(conn, id, &d.path, family)).is_some());
    if let Some(l) = live {
        found.extend(definitions_from_live(l, lang, |s| s.name == name));
    }
    let dir = from.rsplit_once('/').map_or("", |(d, _)| d);
    found.sort_by(|a, b| {
        let place = |d: &Definition| {
            if d.path == from {
                0
            } else if d.path.rsplit_once('/').map_or("", |(d, _)| d) == dir {
                1
            } else {
                2
            }
        };
        (place(a), a.kind.rank(), &a.path, a.line).cmp(&(place(b), b.kind.rank(), &b.path, b.line))
    });
    found.truncate(MAX_DEFINITIONS);
    Ok(found)
}

/// Symbols whose name contains `query` (ignoring case), for ⌘T: whole-name
/// matches first, then those starting with it, then the rest.
pub fn workspace_symbols(conn: &Connection, query: &str, limit: usize) -> Result<Vec<Definition>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    // Starting with it: a range over the NOCASE index.
    let upper = format!("{query}\u{10FFFF}");
    let mut found = read_definitions(
        conn,
        &format!("SELECT {DEFINITION_COLUMNS} WHERE s.name >= ?1 AND s.name < ?2 AND s.kind != 'impl' LIMIT ?3"),
        params![query, upper, (MAX_DEFINITIONS * 2) as i64],
    )?;
    // Containing it elsewhere: a scan, so only once the query says enough.
    if found.len() < limit && query.chars().count() >= 2 {
        let more = read_definitions(
            conn,
            &format!(
                "SELECT {DEFINITION_COLUMNS} WHERE instr(lower(s.name), lower(?1)) > 1 AND s.kind != 'impl' LIMIT ?2"
            ),
            params![query, (MAX_DEFINITIONS * 2) as i64],
        )?;
        found.extend(more);
    }
    let q = query.to_lowercase();
    found.sort_by_cached_key(|d| {
        let n = d.name.to_lowercase();
        let how = if n == q { 0 } else if n.starts_with(&q) { 1 } else { 2 };
        (how, d.kind.rank(), d.name.len(), d.path.clone(), d.line)
    });
    found.truncate(limit);
    Ok(found)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOccurrences {
    pub path: String,
    pub occurrences: Vec<Occurrence>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct References {
    pub files: Vec<FileOccurrences>,
    pub total: usize,
    /// Stopped at `MAX_OCCURRENCES`.
    pub truncated: bool,
}

/// Candidates parsed at a time between cancellation checks.
const REFERENCE_CHUNK: usize = 64;

/// Where `name` occurs as code, in the indexed files of the same language
/// family as `from` (and in the live document, from its unsaved text).
///
/// The word index narrows the files down (every identifier `foo_bar` is
/// also the phrase "foo bar" to it); each candidate's stored text is then
/// parsed, so a word in a comment or a string doesn't count.
pub fn find_references(
    conn: &Connection,
    name: &str,
    from: &str,
    live: Option<Live>,
    cancelled: &dyn Fn() -> bool,
) -> Result<References> {
    let mut out = References::default();
    let Some(lang) = live.and_then(|l| Lang::detect(l.path, l.text)).or_else(|| Lang::from_path(from)) else {
        return Ok(out);
    };
    let family = lang.family();

    if let Some(l) = live {
        let found = occurrences(lang, l.text, name);
        if !found.is_empty() {
            out.total += found.len();
            out.files.push(FileOccurrences { path: l.path.to_string(), occurrences: found });
        }
    }

    if !name.chars().any(char::is_alphanumeric) {
        return Ok(out);
    }
    // The files a search for the name would check: the substring index narrows
    // them down best. Each file's text settles it below.
    let mut candidates: Vec<(i64, String, Lang)> =
        crate::search::candidates(conn, &[name.to_string()], &crate::search::SearchOptions::default())?
            .into_iter()
            .filter(|(_, path)| live.is_none_or(|l| l.path != path))
            .filter_map(|(id, path)| {
                let lang = indexed_lang(conn, id, &path, family)?;
                Some((id, path, lang))
            })
            .collect();
    candidates.sort_by(|a, b| a.1.cmp(&b.1));

    for chunk in candidates.chunks(REFERENCE_CHUNK) {
        if cancelled() {
            break;
        }
        let texts: Vec<(&String, Lang, crate::text::Stored)> = chunk
            .iter()
            .filter_map(|(id, path, lang)| Some((path, *lang, crate::text::stored(conn, *id).ok()??)))
            .collect();
        let found: Vec<FileOccurrences> = texts
            .into_par_iter()
            .filter_map(|(path, lang, stored)| {
                // Parsing is the slow part: only where the name is there at all.
                let text = stored.unpack().filter(|t| t.contains(name))?;
                let occurrences = occurrences(lang, &text, name);
                (!occurrences.is_empty()).then(|| FileOccurrences { path: path.clone(), occurrences })
            })
            .collect();
        for mut file in found {
            let room = MAX_OCCURRENCES.saturating_sub(out.total);
            if file.occurrences.len() > room {
                file.occurrences.truncate(room);
                out.truncated = true;
            }
            out.total += file.occurrences.len();
            if !file.occurrences.is_empty() {
                out.files.push(file);
            }
        }
        if out.truncated {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_query_compiles() {
        for lang in Lang::ALL {
            assert!(defs(lang).is_some(), "{} query", lang.name());
        }
    }

    #[test]
    fn languages_from_paths_and_shebangs() {
        assert_eq!(Lang::from_path("/a/b/x.PY"), Some(Lang::Python));
        assert_eq!(Lang::from_path("/a/Rakefile"), Some(Lang::Ruby));
        assert_eq!(Lang::from_path("/a/x.tsx"), Some(Lang::Tsx));
        assert_eq!(Lang::from_path("/a/notes.txt"), None);
        assert_eq!(Lang::from_shebang("#!/usr/bin/env python3\nprint()"), Some(Lang::Python));
        assert_eq!(Lang::from_shebang("#!/bin/bash -e\n"), Some(Lang::Bash));
        assert_eq!(Lang::from_shebang("#!/usr/bin/env -S node --flag\n"), Some(Lang::JavaScript));
        assert_eq!(Lang::from_shebang("no shebang"), None);
    }

    #[test]
    fn long_lines_are_cut_around_the_name() {
        let line = format!("x = [{}target{}]", "a, ".repeat(300), ", b".repeat(300));
        let hits = occurrences(Lang::Python, &line, "target");
        assert_eq!(hits.len(), 1);
        let o = &hits[0];
        assert!(o.line_text.chars().count() <= LINE_TEXT_MAX + 1);
        let utf16: Vec<u16> = o.line_text.encode_utf16().collect();
        let shown = String::from_utf16(&utf16[o.text_col as usize..(o.text_col + o.len) as usize]).unwrap();
        assert_eq!(shown, "target");
        assert_eq!(o.col as usize, line.find("target").unwrap());
    }
}
