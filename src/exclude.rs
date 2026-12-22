//! What the user leaves out of the index (Settings › Paths & files): patterns
//! as in a `.gitignore` (`.next-*`, `*.bak`, `/notes/old`), or, after `re:`, a
//! regular expression tried on the path inside the indexed folder
//! (`dev/app/.next-e2e/server.js`). A pattern that starts with an indexed
//! folder's own path means that one place. A folder that matches is left out whole.

use std::path::{Path, PathBuf};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use regex::Regex;

pub const REGEX_PREFIX: &str = "re:";

/// The patterns, for one indexed folder.
pub struct Excludes {
    globs: Gitignore,
    regexes: Vec<Regex>,
}

/// Why a pattern can't be used, if it can't.
pub fn check(pattern: &str) -> Result<(), String> {
    match pattern.strip_prefix(REGEX_PREFIX) {
        Some("") => Err("the expression is empty".into()),
        Some(re) => {
            let re = Regex::new(re).map_err(|e| e.to_string())?;
            if re.is_match("") {
                return Err("it matches everything".into());
            }
            Ok(())
        }
        None if pattern.trim().is_empty() => Err("the pattern is empty".into()),
        None if pattern.starts_with(['!', '#']) => Err("a pattern can't start with ! or #".into()),
        None if pattern.chars().all(|c| matches!(c, '*' | '/')) => Err("it matches everything".into()),
        None => GitignoreBuilder::new("/").add_line(None, pattern).map(|_| ()).map_err(|e| e.to_string()),
    }
}

impl Excludes {
    /// Patterns that can't be used are reported and skipped.
    pub fn new(root: &Path, patterns: &[String]) -> Self {
        let mut globs = GitignoreBuilder::new(root);
        let mut regexes = Vec::new();
        let own = escape(&root.to_string_lossy());
        for p in patterns {
            if let Err(e) = check(p) {
                say_err!("ignoring the exclusion {p:?}: {e}");
            } else if let Some(re) = p.strip_prefix(REGEX_PREFIX) {
                regexes.extend(Regex::new(re).ok());
            } else {
                let inside = p.strip_prefix(&own).filter(|rest| rest.len() > 1 && rest.starts_with('/'));
                let _ = globs.add_line(None, inside.unwrap_or(p));
            }
        }
        Excludes { globs: globs.build().unwrap_or_else(|_| Gitignore::empty()), regexes }
    }

    pub fn is_empty(&self) -> bool {
        self.globs.is_empty() && self.regexes.is_empty()
    }

    /// Whether `path`, `rel` inside the indexed folder, is itself left out
    /// (not whether a folder above it is).
    pub fn matches(&self, path: &Path, rel: &Path, is_dir: bool) -> bool {
        if rel.as_os_str().is_empty() {
            return false; // the indexed folder itself
        }
        self.globs.matched(path, is_dir).is_ignore()
            || (!self.regexes.is_empty() && {
                let rel = rel.to_string_lossy();
                self.regexes.iter().any(|re| re.is_match(&rel))
            })
    }

    /// Whether a file is left out, by itself or with a folder above it.
    pub fn covers_file(&self, root: &Path, path: &Path) -> bool {
        let Ok(rel) = path.strip_prefix(root) else { return false };
        if self.is_empty() {
            return false;
        }
        let (mut at, mut inside) = (root.to_path_buf(), PathBuf::new());
        let mut parts = rel.components().peekable();
        while let Some(c) = parts.next() {
            at.push(c);
            inside.push(c);
            if self.matches(&at, &inside, parts.peek().is_some()) {
                return true;
            }
        }
        false
    }
}

/// The patterns over every indexed folder.
pub struct ExcludeSet(Vec<(PathBuf, Excludes)>);

impl ExcludeSet {
    pub fn new(roots: &[PathBuf], patterns: &[String]) -> Self {
        ExcludeSet(roots.iter().map(|r| (r.clone(), Excludes::new(r, patterns))).collect())
    }

    /// Whether no indexed folder that holds the file lists it.
    pub fn covers_file(&self, path: &Path) -> bool {
        let mut holding = self.0.iter().filter(|(r, _)| path.starts_with(r)).peekable();
        holding.peek().is_some() && holding.all(|(r, x)| x.covers_file(r, path))
    }
}

/// A name or path as a pattern that means just that one.
pub fn escape(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let last = name.chars().count().saturating_sub(1);
    for (i, c) in name.chars().enumerate() {
        if matches!(c, '*' | '?' | '[' | ']' | '{' | '}' | '\\')
            || (i == 0 && matches!(c, '!' | '#'))
            || (i == last && c == ' ')
        {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covers(pattern: &str, rel: &str) -> bool {
        let root = Path::new("/r");
        Excludes::new(root, &[pattern.to_string()]).covers_file(root, &root.join(rel))
    }

    #[test]
    fn patterns_as_in_a_gitignore() {
        assert!(covers(".next-*", "app/.next-e2e/server/a.js"));
        assert!(!covers(".next-*", "app/.next/a.js"));
        assert!(covers("*.bak", "x/y.bak"));
        assert!(covers("/dev/old", "dev/old/a.md"));
        assert!(!covers("/old", "dev/old/a.md"), "from the indexed folder down");
        for name in ["a[1]", "{x}", "!b", "#c", "d*", "e "] {
            assert!(covers(&escape(name), &format!("in/{name}/x.md")), "{name:?}");
        }
        assert!(!covers(&escape("d*"), "in/dd/x.md"));
    }

    #[test]
    fn a_whole_path_means_one_place() {
        assert!(covers("/r/dev/old", "dev/old/a.md"));
        assert!(!covers("/r/dev/old", "more/dev/old/a.md"));
        assert!(!covers("/s/dev/old", "dev/old/a.md"), "another indexed folder's");
        let roots = [PathBuf::from("/r"), PathBuf::from("/r/dev")];
        let set = ExcludeSet::new(&roots, &["/r/dev".into()]);
        assert!(!set.covers_file(Path::new("/r/dev/a.md")), "indexed by itself too");
        assert!(!set.covers_file(Path::new("/elsewhere/a.md")));
    }

    #[test]
    fn regular_expressions_on_the_path_inside_the_folder() {
        assert!(covers(r"re:(^|/)\.next-[a-z0-9]{2,}", "app/.next-e2e/a.js"));
        assert!(covers(r"re:^logs/2025-\d\d/", "logs/2025-03/a.log"));
        assert!(!covers(r"re:^logs/2025-\d\d/", "old/logs/2025-03/a.log"));
        assert!(!covers(r"re:^r/", "x.md"), "the folder's own path is no part of it");
    }

    #[test]
    fn unusable_patterns_are_refused_and_skipped() {
        for p in ["re:(", "re:", "re:.*", "", " ", "!x", "*", "**", "/"] {
            assert!(check(p).is_err(), "{p:?}");
        }
        for p in ["re:a+", ".next-*", "*.js", "/dev/x"] {
            assert!(check(p).is_ok(), "{p:?}");
        }
        assert!(!covers("re:(", "a.md"));
    }
}
