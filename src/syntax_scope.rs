//! Find in code, in comments, or in strings only: which parts of a document
//! are which, by its syntax.
//!
//! - Source files in the languages Kairo parses ([`crate::symbols::Lang`]):
//!   comment and string nodes from tree-sitter; everything else is code.
//! - Markdown: fenced and indented-by-fence code blocks and `inline code` are
//!   code, `<!-- … -->` comments; the rest is text.
//! - Plain text and logs: all text.
//! - Anything else (JSON, YAML, CSV, …): no way to tell, so with a filter set
//!   such a file is left out (and counted), never matched wrongly.

use serde::{Deserialize, Serialize};
use tree_sitter::Node;

use crate::symbols::{self, Lang};

/// Where in a file to find.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyntaxScope {
    #[default]
    Anywhere,
    Code,
    /// Comments in code, and prose: Markdown outside code, plain text.
    Comments,
    Strings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Code,
    Comment,
    Str,
    Text,
}

impl SyntaxScope {
    fn takes(self, p: Part) -> bool {
        match self {
            SyntaxScope::Anywhere => true,
            SyntaxScope::Code => p == Part::Code,
            SyntaxScope::Comments => matches!(p, Part::Comment | Part::Text),
            SyntaxScope::Strings => p == Part::Str,
        }
    }
}

/// The parts of a document that aren't its default part, in order:
/// (start, end, part) in bytes. Everything else is `default`.
pub struct Regions {
    spans: Vec<(usize, usize, Part)>,
    default: Part,
}

impl Regions {
    /// The part at byte `at`.
    pub fn at(&self, at: usize) -> Part {
        let i = self.spans.partition_point(|s| s.1 <= at);
        match self.spans.get(i) {
            Some(&(s, e, p)) if s <= at && at < e => p,
            _ => self.default,
        }
    }
}

fn ext(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

const TEXT_EXTS: &[&str] = &["txt", "text", "log", "rst", "adoc", "org"];

/// Whether files like `path` are plain text (all of them prose).
pub fn is_text_file(path: &str) -> bool {
    TEXT_EXTS.contains(&ext(path).as_str())
}

fn is_string_kind(k: &str) -> bool {
    (k.contains("string") && !k.contains("type"))
        || k.contains("char_literal")
        || k.contains("character_literal")
        || k.contains("rune_literal")
        || k.contains("heredoc")
        // A regex literal is a pattern, not code (as Find All References has it).
        || k.contains("regex")
}

/// Code inside a string: `${x}`, `#{x}`, `$(x)`, f-string braces.
fn is_interpolation(k: &str) -> bool {
    k.contains("interpolat") || k.contains("substitution") || k.contains("expansion")
}

/// A string, minus the code interpolated into it (which is collected as
/// what it is: code, or a nested string or comment).
fn collect_string(node: Node, out: &mut Vec<(usize, usize, Part)>) {
    let mut from = node.start_byte();
    let mut stack = vec![node];
    let mut inner: Vec<Node> = Vec::new();
    while let Some(n) = stack.pop() {
        let mut c = n.walk();
        let kids: Vec<Node> = n.children(&mut c).collect();
        for k in kids.into_iter().rev() {
            if is_interpolation(k.kind()) {
                inner.push(k);
            } else {
                stack.push(k);
            }
        }
    }
    inner.sort_by_key(|n| n.start_byte());
    for i in inner {
        if i.start_byte() < from {
            continue;
        }
        if i.start_byte() > from {
            out.push((from, i.start_byte(), Part::Str));
        }
        collect(i, out);
        from = i.end_byte();
    }
    if node.end_byte() > from {
        out.push((from, node.end_byte(), Part::Str));
    }
}

fn collect(node: Node, out: &mut Vec<(usize, usize, Part)>) {
    let k = node.kind();
    if k.contains("comment") {
        out.push((node.start_byte(), node.end_byte(), Part::Comment));
        return;
    }
    if node.is_named() && is_string_kind(k) {
        collect_string(node, out);
        return;
    }
    let mut c = node.walk();
    for child in node.children(&mut c) {
        collect(child, out);
    }
}

/// Code blocks, inline code and HTML comments in Markdown.
fn markdown_regions(text: &str) -> Vec<(usize, usize, Part)> {
    let mut out = Vec::new();
    let mut fence: Option<(u8, usize, usize)> = None; // (char, length, start of block)
    let mut pos = 0;
    let bytes = text.as_bytes();
    while pos < text.len() {
        let end = memchr::memchr(b'\n', &bytes[pos..]).map_or(text.len(), |i| pos + i);
        let line = &text[pos..end];
        let trimmed = line.trim_start();
        let run = |c: u8| trimmed.bytes().take_while(|&b| b == c).count();
        match fence {
            Some((c, len, start)) => {
                if run(c) >= len && trimmed.trim_end().bytes().all(|b| b == c) {
                    out.push((start, end, Part::Code));
                    fence = None;
                }
            }
            None => {
                let (bt, tl) = (run(b'`'), run(b'~'));
                if bt >= 3 {
                    fence = Some((b'`', bt, pos));
                } else if tl >= 3 {
                    fence = Some((b'~', tl, pos));
                } else {
                    inline_regions(line, pos, &mut out);
                }
            }
        }
        pos = end + 1;
    }
    if let Some((_, _, start)) = fence {
        out.push((start, text.len(), Part::Code)); // unclosed: to the end
    }
    out
}

fn inline_regions(line: &str, base: usize, out: &mut Vec<(usize, usize, Part)>) {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if line[i..].starts_with("<!--") {
            let close = line[i + 4..].find("-->").map_or(b.len(), |j| i + 4 + j + 3);
            out.push((base + i, base + close, Part::Comment));
            i = close;
        } else if b[i] == b'`' {
            let n = line[i..].bytes().take_while(|&c| c == b'`').count();
            let ticks = &line[i..i + n];
            match line[i + n..].find(ticks) {
                Some(j) => {
                    let close = i + n + j + n;
                    out.push((base + i, base + close, Part::Code));
                    i = close;
                }
                None => i += n,
            }
        } else {
            i += 1;
        }
    }
}

/// Which parts of `text` (the file at `path`) are which; None when Kairo
/// can't tell for this kind of file.
pub fn regions(path: &str, text: &str) -> Option<Regions> {
    if matches!(ext(path).as_str(), "md" | "markdown" | "mdx") {
        return Some(Regions { spans: markdown_regions(text), default: Part::Text });
    }
    if let Some(lang) = Lang::detect(path, text) {
        let tree = symbols::parse(lang, text)?;
        let mut spans = Vec::new();
        collect(tree.root_node(), &mut spans);
        spans.sort_by_key(|s| s.0);
        return Some(Regions { spans, default: Part::Code });
    }
    if is_text_file(path) {
        return Some(Regions { spans: Vec::new(), default: Part::Text });
    }
    None
}

/// `ranges` (byte ranges of hits in `text`) kept to `scope`; None when the
/// file's parts can't be told (and the scope isn't Anywhere).
pub fn filter(path: &str, text: &str, ranges: Vec<(usize, usize)>, scope: SyntaxScope) -> Option<Vec<(usize, usize)>> {
    if scope == SyntaxScope::Anywhere || ranges.is_empty() {
        return Some(ranges);
    }
    let r = regions(path, text)?;
    Some(ranges.into_iter().filter(|&(s, _)| scope.takes(r.at(s))).collect())
}

/// For a file read line by line (a large log, a big file on disk): can it be
/// searched with `scope` at all? Only as plain text.
pub fn streamable(path: &str, scope: SyntaxScope) -> bool {
    match scope {
        SyntaxScope::Anywhere => true,
        SyntaxScope::Comments => is_text_file(path),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(path: &str, text: &str, needle: &str, scope: SyntaxScope) -> Vec<usize> {
        let ranges: Vec<(usize, usize)> = text.match_indices(needle).map(|(i, m)| (i, i + m.len())).collect();
        filter(path, text, ranges, scope).map(|v| v.into_iter().map(|r| r.0).collect()).unwrap_or_default()
    }

    #[test]
    fn code_comments_and_strings_in_source() {
        let src = "// timeout here\nlet timeout = \"timeout\";\n/* timeout */ timeout(1);\n";
        let all = kept("a.rs", src, "timeout", SyntaxScope::Anywhere);
        assert_eq!(all.len(), 5);
        assert_eq!(kept("a.rs", src, "timeout", SyntaxScope::Comments), vec![all[0], all[3]]);
        assert_eq!(kept("a.rs", src, "timeout", SyntaxScope::Strings), vec![all[2]]);
        assert_eq!(kept("a.rs", src, "timeout", SyntaxScope::Code), vec![all[1], all[4]]);
    }

    #[test]
    fn code_interpolated_into_a_string_is_code() {
        let src = "const s = `id ${id} and ${f(id)}`;\n";
        let all = kept("a.js", src, "id", SyntaxScope::Anywhere);
        assert_eq!(all.len(), 3);
        assert_eq!(kept("a.js", src, "id", SyntaxScope::Strings), vec![all[0]]);
        assert_eq!(kept("a.js", src, "id", SyntaxScope::Code), vec![all[1], all[2]]);
    }

    #[test]
    fn python_strings_and_comments() {
        let src = "x = 'key'  # key\nkey = 1\n";
        assert_eq!(kept("a.py", src, "key", SyntaxScope::Strings).len(), 1);
        assert_eq!(kept("a.py", src, "key", SyntaxScope::Comments).len(), 1);
        assert_eq!(kept("a.py", src, "key", SyntaxScope::Code), vec![17]);
    }

    #[test]
    fn markdown_prose_and_code() {
        let md = "Use key here.\n\n```js\nconst key = 1;\n```\n\nThe `key` and <!-- key --> key.\n";
        let all = kept("n.md", md, "key", SyntaxScope::Anywhere);
        assert_eq!(all.len(), 5);
        assert_eq!(kept("n.md", md, "key", SyntaxScope::Code), vec![all[1], all[2]]);
        assert_eq!(kept("n.md", md, "key", SyntaxScope::Comments), vec![all[0], all[3], all[4]]);
        assert!(kept("n.md", md, "key", SyntaxScope::Strings).is_empty());
    }

    #[test]
    fn unknown_files_are_left_out_unless_anywhere() {
        assert!(filter("c.yaml", "key: 1", vec![(0, 3)], SyntaxScope::Code).is_none());
        assert_eq!(filter("c.yaml", "key: 1", vec![(0, 3)], SyntaxScope::Anywhere), Some(vec![(0, 3)]));
        assert_eq!(filter("n.txt", "key", vec![(0, 3)], SyntaxScope::Comments), Some(vec![(0, 3)]));
        assert_eq!(filter("n.txt", "key", vec![(0, 3)], SyntaxScope::Code), Some(vec![]));
        assert!(streamable("big.log", SyntaxScope::Comments) && !streamable("big.log", SyntaxScope::Code));
    }
}
