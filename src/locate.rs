//! Which file a path in a stack trace or a compiler message means.
//!
//! Traces name files every which way: absolute paths on this machine, absolute
//! paths on the machine that crashed (`/home/ci/build/app/src/main.py`),
//! paths relative to wherever the tool ran (`src/main.rs`), or, for Java, only
//! a package and a file name. So: an existing path is taken as it is; a
//! relative one is tried beside the file it was found in and in the folders
//! above; and failing that, the indexed files ending in the longest tail of
//! the path that any of them ends in.

use std::path::Path;

use anyhow::Result;
use rusqlite::Connection;

/// Most candidates returned when a hint is ambiguous.
const MAX_CANDIDATES: usize = 50;

/// Candidate files for `hint`, best first. `from` is the file the hint was
/// found in: relative paths are tried against its folder and those above it,
/// and among several matches, those sharing more of its path come first.
pub fn resolve_hint(conn: &Connection, hint: &str, from: Option<&str>) -> Result<Vec<String>> {
    let hint = normalize(hint);
    if hint.is_empty() {
        return Ok(Vec::new());
    }

    let path = Path::new(&hint);
    if path.is_absolute() && path.is_file() {
        if let Ok(p) = path.canonicalize() {
            return Ok(vec![p.to_string_lossy().into_owned()]);
        }
    }

    // The path's components, without the leading `/`, `./` and `../`.
    let parts: Vec<&str> = hint
        .split('/')
        .filter(|c| !c.is_empty() && *c != "." && *c != "..")
        .collect();
    if parts.is_empty() {
        return Ok(Vec::new());
    }
    let relative = parts.join("/");

    // Beside the file it was found in, or in a folder above it.
    if !path.is_absolute() {
        if let Some(dir) = from.and_then(|f| Path::new(f).parent()) {
            for base in dir.ancestors() {
                let candidate = base.join(&relative);
                if candidate.is_file() {
                    if let Ok(p) = candidate.canonicalize() {
                        return Ok(vec![p.to_string_lossy().into_owned()]);
                    }
                }
            }
        }
    }

    // The indexed files ending in the longest tail that any of them ends in.
    let mut stmt = conn.prepare_cached("SELECT path FROM files WHERE substr(path, -length(?1)) = ?1 LIMIT ?2")?;
    for start in 0..parts.len() {
        let tail = format!("/{}", parts[start..].join("/"));
        let rows = stmt.query_map(rusqlite::params![tail, (MAX_CANDIDATES * 4) as i64], |r| r.get::<_, String>(0))?;
        let mut found: Vec<String> = rows.filter_map(|r| r.ok()).collect();
        if found.is_empty() {
            continue;
        }
        if let Some(from) = from {
            found.sort_by_key(|p| (std::cmp::Reverse(shared_prefix(p, from)), p.len()));
        } else {
            found.sort_by_key(|p| p.len());
        }
        found.truncate(MAX_CANDIDATES);
        return Ok(found);
    }
    Ok(Vec::new())
}

/// `file://` and quotes off, `~` expanded, `\` as `/`.
fn normalize(hint: &str) -> String {
    let mut h = hint.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
    if let Some(rest) = h.strip_prefix("file://") {
        h = rest.to_string();
    }
    h = h.replace('\\', "/");
    if let Some(rest) = h.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            h = home.join(rest).to_string_lossy().into_owned();
        }
    }
    h
}

/// How many leading path components two paths share.
fn shared_prefix(a: &str, b: &str) -> usize {
    a.split('/').zip(b.split('/')).take_while(|(x, y)| x == y).count()
}
