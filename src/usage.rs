//! What takes the space in the index, for Settings › Paths & files: the
//! folders where the weight sits, folder names that repeat, file types.
//!
//! A file's share is its stored text (exact) plus a part of the search tables
//! (by the length of its text), so that the shares add up to the database.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

use crate::exclude::{escape, ExcludeSet};

/// Rows listed in a view.
const MAX_ROWS: usize = 40;
/// A folder is "where the weight sits" from this share of the index.
const HEAVY_SHARE: f64 = 0.015;
/// A repeated name is one to look for while no single folder holds more of it.
const ONE_OF_MANY: f64 = 0.75;
/// What a file costs besides its text: its row, its entries.
const PER_FILE: u64 = 256;

pub struct FileUse {
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Row {
    /// A folder's path, a repeated name's pattern, or a type's extension.
    pub key: String,
    pub files: u64,
    pub bytes: u64,
    /// Folders inside it (a folder), or how many folders share it (a name).
    pub folders: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Usage {
    pub bytes: u64,
    pub files: u64,
    pub heavy: Vec<Row>,
    pub names: Vec<Row>,
    pub types: Vec<Row>,
    /// The index is still being converted: sizes aren't known yet.
    pub pending: bool,
}

/// The indexed folders, as stored.
pub fn roots(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT path FROM indexed_folders")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every indexed file and its share of the database.
pub fn load(conn: &Connection) -> Result<Vec<FileUse>> {
    let pragma = |p: &str| conn.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, u64>(0));
    let used = (pragma("page_count")? - pragma("freelist_count")?) * pragma("page_size")?;
    let mut stmt = conn.prepare_cached(
        "SELECT f.path, COALESCE(t.size, 0), COALESCE(length(t.data), 0)
         FROM files f LEFT JOIN file_text t ON t.file_id = f.id ORDER BY f.path",
    )?;
    let files: Vec<(String, u64, u64)> =
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let text: u64 = files.iter().map(|f| f.1).sum();
    let own: u64 = files.iter().map(|f| f.2 + PER_FILE).sum();
    let shared = used.saturating_sub(own) as f64 / text.max(1) as f64;
    Ok(files
        .into_iter()
        .map(|(path, size, data)| FileUse { path, bytes: data + PER_FILE + (size as f64 * shared) as u64 })
        .collect())
}

/// Indexed folders that aren't inside another one.
fn outermost(roots: &[String]) -> Vec<&String> {
    roots.iter().filter(|r| !roots.iter().any(|o| o != *r && r.starts_with(&format!("{o}/")))).collect()
}

/// The totals of every folder at or below an indexed one.
fn folders<'a>(files: &'a [FileUse], roots: &[String]) -> BTreeMap<&'a str, Row> {
    let tops = outermost(roots);
    let mut out: BTreeMap<&str, Row> = BTreeMap::new();
    for f in files {
        let Some(top) = tops.iter().find(|r| f.path.strip_prefix(r.as_str()).is_some_and(|p| p.starts_with('/')))
        else {
            continue;
        };
        let mut end = f.path.len();
        while let Some(at) = f.path[..end].rfind('/').filter(|at| *at >= top.len()) {
            end = at;
            let row = out.entry(&f.path[..end]).or_default();
            row.files += 1;
            row.bytes += f.bytes;
            if end == top.len() {
                break;
            }
        }
    }
    let dirs: Vec<&str> = out.keys().copied().collect();
    for d in dirs {
        out.get_mut(d).expect("a key").key = d.to_string();
        if let Some(parent) = d.rfind('/').and_then(|at| out.get_mut(&d[..at])) {
            parent.folders += 1;
        }
    }
    out
}

fn largest(mut rows: Vec<Row>, limit: usize) -> Vec<Row> {
    rows.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.key.cmp(&b.key)));
    rows.truncate(limit);
    rows
}

/// The folders directly in `parent` (or the indexed folders), largest first.
pub fn children(files: &[FileUse], roots: &[String], parent: Option<&str>) -> Vec<Row> {
    let all = folders(files, roots);
    let rows = match parent {
        None => outermost(roots).iter().filter_map(|r| all.get(r.as_str())).cloned().collect(),
        Some(p) => all
            .iter()
            .filter(|(d, _)| d.strip_prefix(p).and_then(|r| r.strip_prefix('/')).is_some_and(|r| !r.contains('/')))
            .map(|(_, r)| r.clone())
            .collect(),
    };
    largest(rows, 200)
}

/// The folders where the weight sits: the deepest ones holding a fair share of
/// the index. One above them counts only if most of its weight is elsewhere.
fn heavy(all: &BTreeMap<&str, Row>, roots: &[String], total: u64) -> Vec<Row> {
    let least = (total as f64 * HEAVY_SHARE).max(1.0) as u64;
    let mut covered: HashMap<&str, u64> = HashMap::new();
    let mut out = Vec::new();
    // Deepest first.
    let mut dirs: Vec<(&str, &Row)> = all.iter().map(|(d, r)| (*d, r)).collect();
    dirs.sort_by_key(|(d, _)| std::cmp::Reverse(d.matches('/').count()));
    for (dir, row) in dirs {
        let mut inside = covered.get(dir).copied().unwrap_or(0);
        let rest = row.bytes.saturating_sub(inside);
        if rest >= least && rest * 2 >= row.bytes && !roots.iter().any(|r| r == dir) {
            out.push(row.clone());
            inside = row.bytes;
        }
        if let Some(at) = dir.rfind('/') {
            *covered.entry(&dir[..at]).or_default() += inside;
        }
    }
    largest(out, MAX_ROWS)
}

/// The start a family of names shares: `.next-e2e` → `.next`, `build_2` → `build`.
fn stem(name: &str) -> &str {
    let from = name.len() - name.trim_start_matches('.').len();
    match name[from..].find(|c: char| !c.is_alphanumeric()) {
        Some(at) if at > 0 => &name[..from + at],
        _ => name,
    }
}

fn common_start(names: &[&str]) -> String {
    let first = names[0];
    let mut end = first.len();
    for n in names {
        end = first.char_indices().map(|(i, c)| (i, i + c.len_utf8())).take_while(|(i, e)| {
            n.get(*i..*e) == first.get(*i..*e)
        }).last().map_or(0, |(_, e)| e).min(end);
    }
    first[..end].to_string()
}

/// Folder names found in several places, as the pattern that leaves them all
/// out: the same name (`.results`), or a family with a shared start before a
/// dash, dot or underscore (`.next-*`).
fn names(all: &BTreeMap<&str, Row>, roots: &[String]) -> Vec<Row> {
    let name_of = |d: &str| d.rfind('/').map_or(0, |at| at + 1);
    let mut by_stem: HashMap<&str, Vec<(&str, &Row)>> = HashMap::new();
    for (dir, row) in all {
        if roots.iter().any(|r| r == dir) {
            continue;
        }
        by_stem.entry(stem(&dir[name_of(dir)..])).or_default().push((dir, row));
    }
    let sum = |key: String, dirs: &[(&str, &Row)]| -> Option<Row> {
        // One inside another counts once. (`dirs` is sorted by path.)
        let set: HashSet<&str> = dirs.iter().map(|d| d.0).collect();
        let mut row = Row { key, ..Row::default() };
        let mut most = 0;
        for (dir, r) in dirs {
            let nested = dir.match_indices('/').any(|(at, _)| set.contains(&dir[..at]));
            if !nested {
                row.files += r.files;
                row.bytes += r.bytes;
                row.folders += 1;
                most = most.max(r.bytes);
            }
        }
        // One that holds nearly all of it is a large folder, not a name to look for.
        (row.folders > 1 && most as f64 <= row.bytes as f64 * ONE_OF_MANY).then_some(row)
    };
    let mut out = Vec::new();
    for (stem, dirs) in by_stem {
        let mut distinct: Vec<&str> = dirs.iter().map(|(d, _)| &d[name_of(d)..]).collect();
        distinct.sort_unstable();
        distinct.dedup();
        // The family without the bare name, which is often another thing
        // (`.next` is skipped already, `.next-e2e` isn't).
        let family: Vec<&str> = distinct.iter().copied().filter(|n| *n != stem).collect();
        if family.len() > 1 {
            let start = common_start(&family);
            if start.len() > stem.len() {
                let members: Vec<_> =
                    dirs.iter().copied().filter(|(d, _)| d[name_of(d)..].starts_with(&start)).collect();
                out.extend(sum(format!("{}*", escape(&start)), &members));
            } else if stem.starts_with('.') {
                out.extend(sum(format!("{}*", escape(stem)), &dirs));
                continue;
            }
        }
        for n in distinct {
            let members: Vec<_> = dirs.iter().copied().filter(|(d, _)| &d[name_of(d)..] == n).collect();
            out.extend(sum(escape(n), &members));
        }
    }
    largest(out, MAX_ROWS)
}

fn types(files: &[FileUse]) -> Vec<Row> {
    let mut by: HashMap<String, Row> = HashMap::new();
    for f in files {
        let name = &f.path[f.path.rfind('/').map_or(0, |at| at + 1)..];
        let ext = name.rfind('.').filter(|at| *at > 0).map_or(String::new(), |at| name[at + 1..].to_lowercase());
        let row = by.entry(ext).or_default();
        row.files += 1;
        row.bytes += f.bytes;
    }
    largest(by.into_iter().map(|(key, r)| Row { key, ..r }).collect(), MAX_ROWS)
}

pub fn overview(files: &[FileUse], roots: &[String]) -> Usage {
    let all = folders(files, roots);
    let bytes = files.iter().map(|f| f.bytes).sum();
    Usage {
        bytes,
        files: files.len() as u64,
        heavy: heavy(&all, roots, bytes),
        names: names(&all, roots),
        types: types(files),
        pending: false,
    }
}

/// How many indexed files `pattern` would leave out, and their share.
pub fn preview(files: &[FileUse], roots: &[String], pattern: &str) -> Result<Row, String> {
    crate::exclude::check(pattern)?;
    let roots: Vec<PathBuf> = roots.iter().map(PathBuf::from).collect();
    let rules = ExcludeSet::new(&roots, &[pattern.to_string()]);
    let mut row = Row { key: pattern.to_string(), ..Row::default() };
    for f in files {
        if rules.covers_file(Path::new(&f.path)) {
            row.files += 1;
            row.bytes += f.bytes;
        }
    }
    Ok(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<FileUse> {
        [
            ("/r/app/.next/a.js", 5),
            ("/r/app/.next-e2e/a.js", 100),
            ("/r/app/.next-e2e/deep/.next-x/b.js", 50),
            ("/r/app/.next-prof/a.js", 60),
            ("/r/app/e2e/.results/t.json", 500),
            ("/r/lib/.results/t.json", 40),
            ("/r/lib/__snap__/a.txt", 200),
            ("/r/app/__snap__/a.txt", 200),
            ("/r/docs/a.md", 3),
            ("/r/lib/docs/b.md", 2),
        ]
        .map(|(p, bytes)| FileUse { path: p.into(), bytes })
        .into()
    }

    fn row<'a>(rows: &'a [Row], key: &str) -> &'a Row {
        rows.iter().find(|r| r.key == key).unwrap_or_else(|| panic!("{key} not in {rows:?}"))
    }

    #[test]
    fn finds_the_pattern_behind_repeated_folders() {
        let u = overview(&files(), &["/r".into()]);
        let next = row(&u.names, ".next-*");
        assert_eq!((next.folders, next.files, next.bytes), (2, 3, 210), "one inside another counts once");
        assert_eq!(row(&u.names, "__snap__").bytes, 400);
        assert_eq!(u.names[0].key, "__snap__", "largest first");
        assert!(!u.names.iter().any(|r| r.key == ".results"), "one folder holds nearly all of it");
        assert_eq!(row(&u.names, "docs").folders, 2);
    }

    #[test]
    fn points_at_the_folder_that_holds_the_weight() {
        let u = overview(&files(), &["/r".into()]);
        assert_eq!(u.heavy[0].key, "/r/app/e2e/.results");
        assert!(!u.heavy.iter().any(|r| r.key == "/r/app/e2e" || r.key == "/r"), "{:?}", u.heavy);
        assert_eq!(u.bytes, 1160);
        assert_eq!(row(&u.types, "json").bytes, 540);
    }

    #[test]
    fn opens_a_folder_at_a_time() {
        let f = files();
        let roots = ["/r".to_string(), "/r/lib".to_string()];
        let top = children(&f, &roots, None);
        assert_eq!(top.len(), 1, "an indexed folder inside another is part of it");
        assert_eq!((top[0].files, top[0].folders), (10, 3));
        let app = children(&f, &roots, Some("/r/app"));
        assert_eq!(app[0].key, "/r/app/e2e");
        assert_eq!(app.len(), 5);
    }

    #[test]
    fn previews_what_a_pattern_leaves_out() {
        let f = files();
        let roots = ["/r".to_string()];
        assert_eq!(preview(&f, &roots, ".next-*").unwrap().files, 3);
        assert_eq!(preview(&f, &roots, r"re:\.json$").unwrap().bytes, 540);
        assert_eq!(preview(&f, &roots, "/lib/.results").unwrap().files, 1);
        assert!(preview(&f, &roots, "re:(").is_err());
        // Still listed by an indexed folder inside, for which the path differs.
        assert_eq!(preview(&f, &["/r".into(), "/r/lib".into()], "/lib/.results").unwrap().files, 0);
    }
}
