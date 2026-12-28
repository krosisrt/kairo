//! Saved queries (SKEIN-68, docs/postgres/PROPOSAL.md §7, §9, §10): one `.sql` file each in
//! `<config dir>/skein/queries/`, beside the macros and scoped as they are. This module reads,
//! checks and writes them; it never runs one. Loading one into a query tab, and running one
//! directly (always reading only), happen in the UI (`ui/src/lib/queries.ts`).
//!
//! The first line holds a query's settings, in the `key=value` style of the ssh config's `#:`
//! lines (DESIGN §4a), in a comment SQL ignores:
//!
//! ```sql
//! --: name="Orders of a customer" word=oc keys="Ctrl+Alt+O" bar engine=postgres groups=Production
//! select id, status, total from orders where customer_id = {{ask:Customer id}};
//! ```
//!
//! - `hosts=` and `groups=`, comma-separated, as a macro's; neither: everywhere. `engine=postgres`
//!   or `sqlite`; none: both. `bar`: on the bar under the results. `run`: choosing it
//!   runs it instead of loading it. `description=`, `icon=`, `color=`: how it looks, as a macro does (since 1.10.0; an
//!   older Kairo does not read a file that has one of them).
//! - A file without that line is a query too, named as its file.
//! - A file that does not read is reported, and the others still load.

use crate::library::{check_look, write_small, writing, Folder, Item};
use crate::macros::{check_keys, keys_form, Fit, Macro, Macros};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// How the first line starts.
const HEAD: &str = "--:";

/// The databases a query is written for: the kinds of host that open as a query tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Postgres,
    Sqlite,
}

impl Engine {
    /// The host's kind in the store.
    pub fn kind(self) -> &'static str {
        match self {
            Engine::Postgres => "postgres",
            Engine::Sqlite => "sqlite",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub name: String,
    /// One line on what it is for, as a macro's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// A Lucide icon for the bar and the list, as a macro's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// `#rrggbb`: the icon's colour, and the label's when there is no icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The word the editor offers to replace by the query.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<String>,
    /// A shortcut, as a macro's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
    #[serde(default)]
    pub bar: bool,
    /// Choosing it (in the list, on the bar, by its shortcut) runs it, reading only, instead of loading it.
    #[serde(default)]
    pub run: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<Engine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    /// The text after the first line, without space at its end.
    pub sql: String,
}

impl Query {
    /// Whether it applies to a database host of that kind and name, in those groups.
    pub fn fit(&self, kind: &str, alias: &str, groups: &[&str]) -> Option<Fit> {
        if self.engine.is_some_and(|e| e.kind() != kind) {
            return None;
        }
        Macros::fit(&self.hosts, &self.groups, alias, groups)
    }
}

/// One file of `queries/`: its query, or why it was not read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct QueryFile {
    /// The file name without `.sql`.
    pub file: String,
    pub query: Option<Query>,
    /// Why there is no query; with one, what of it does not work.
    pub problem: Option<String>,
}

pub fn check(q: &Query) -> Result<(), String> {
    if q.name.trim().is_empty() {
        return Err("a query needs a name".into());
    }
    if q.name.chars().any(char::is_control) || q.name.chars().count() > 200 {
        return Err("the name must be one line of at most 200 characters".into());
    }
    if let Some(w) = &q.word {
        let mut c = w.chars();
        if !c.next().is_some_and(|c| c.is_alphabetic() || c == '_') || !c.all(|c| c.is_alphanumeric() || c == '_') || w.chars().count() > 40 {
            return Err(format!("word={w:?}: one word of letters, digits and _, not starting with a digit"));
        }
    }
    check_look(q.description.as_deref(), q.icon.as_deref(), q.color.as_deref())?;
    if let Some(k) = &q.keys {
        check_keys(k).map_err(|e| format!("keys={k:?}: {e}"))?;
    }
    for (key, list) in [("hosts", &q.hosts), ("groups", &q.groups)] {
        if let Some(bad) = list.iter().find(|v| v.trim().is_empty() || v.trim() != v.as_str() || v.chars().any(|c| c == ',' || c.is_control())) {
            return Err(format!("{key}={bad:?}: names without commas, separated by commas"));
        }
    }
    if q.sql.trim().is_empty() {
        return Err("there is no SQL in it".into());
    }
    Ok(())
}

/// A file's text as a query. `file`: its name without `.sql`, the query's when it has no first
/// line of its own.
pub fn parse(file: &str, text: &str) -> Result<Query, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");
    let mut q = Query { name: file.to_string(), ..Query::default() };
    let mut sql = text.as_str();
    if let Some(rest) = text.strip_prefix(HEAD) {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        sql = after;
        let first = |e: String| format!("the first line: {e}");
        for (k, v) in crate::sshconfig::meta_words(line).map_err(first)? {
            let list = || v.split(',').map(|s| s.trim().to_string()).collect::<Vec<_>>();
            let flag = || match v.as_str() {
                "true" => Ok(true),
                "false" => Ok(false),
                _ => Err(first(format!("{k}={v:?}: write {k}, or leave it out"))),
            };
            match k.as_str() {
                "name" => q.name = v,
                "description" => q.description = Some(v),
                "icon" => q.icon = Some(v),
                "color" => q.color = Some(v),
                "word" => q.word = Some(v),
                "keys" => q.keys = Some(v),
                "bar" => q.bar = flag()?,
                "run" => q.run = flag()?,
                "engine" => {
                    q.engine = Some(match v.as_str() {
                        "postgres" => Engine::Postgres,
                        "sqlite" => Engine::Sqlite,
                        _ => return Err(first(format!("engine={v:?}: postgres or sqlite"))),
                    })
                }
                "hosts" => q.hosts = list(),
                "groups" => q.groups = list(),
                _ => return Err(first(format!("unknown key {k:?} (name, description, icon, color, word, keys, bar, run, engine, hosts, groups)"))),
            }
        }
    }
    q.sql = sql.trim_end().to_string();
    check(&q)?;
    Ok(q)
}

/// A query as its file.
pub fn format(q: &Query) -> String {
    let quoted = |v: &str| {
        let plain = !v.is_empty() && !v.contains(|c: char| c.is_whitespace() || matches!(c, '"' | '\\'));
        if plain { v.to_string() } else { format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"")) }
    };
    let mut line = format!("{HEAD} name=\"{}\"", q.name.replace('\\', "\\\\").replace('"', "\\\""));
    let mut add = |k: &str, v: &str| line.push_str(&format!(" {k}={}", quoted(v)));
    for (key, value) in [("description", &q.description), ("icon", &q.icon), ("color", &q.color)] {
        if let Some(v) = value {
            add(key, v);
        }
    }
    if let Some(w) = &q.word {
        add("word", w);
    }
    if let Some(k) = &q.keys {
        add("keys", k);
    }
    if let Some(e) = q.engine {
        add("engine", e.kind());
    }
    if !q.hosts.is_empty() {
        add("hosts", &q.hosts.join(","));
    }
    if !q.groups.is_empty() {
        add("groups", &q.groups.join(","));
    }
    for (on, flag) in [(q.bar, " bar"), (q.run, " run")] {
        if on {
            line.push_str(flag);
        }
    }
    format!("{line}\n{}\n", q.sql.trim_end())
}

impl Item for Query {
    const WHAT: &'static str = "query";
    const FOLDER: &'static str = "queries";
    const EXTENSION: &'static str = ".sql";
    fn name(&self) -> &str {
        &self.name
    }
    fn read(file: &str, text: &str) -> Result<Self, String> {
        parse(file, text)
    }
    fn write(&self) -> String {
        format(self)
    }
}

/// Where the queries are kept: `queries/` in skein's config folder.
#[derive(Clone, Debug)]
pub struct Store {
    queries: Folder<Query>,
}

impl Store {
    /// `dir`: skein's config folder (the folder of hosts.toml).
    pub fn new(dir: PathBuf) -> Self {
        Self { queries: Folder::new(&dir) }
    }

    pub fn dir(&self) -> &PathBuf {
        self.queries.dir()
    }

    /// The queries' own folder: reading and deleting one.
    pub fn folder(&self) -> &Folder<Query> {
        &self.queries
    }

    /// Every file, by name. A shortcut that a macro or an earlier query has too is taken off the
    /// query and said, so no key does two things.
    pub fn files(&self, macros: &[Macro]) -> Vec<QueryFile> {
        let mut taken: Vec<(String, String)> = macros.iter().filter_map(|m| Some((keys_form(m.keys.as_deref()?), format!("the macro {:?}", m.name)))).collect();
        self.queries
            .files()
            .into_iter()
            .map(|(file, q)| match q {
                Ok(mut q) => {
                    let mut problem = None;
                    if let Some(k) = q.keys.clone() {
                        let form = keys_form(&k);
                        if let Some((_, who)) = taken.iter().find(|(f, _)| *f == form) {
                            problem = Some(format!("its shortcut {k} is {who}'s too: it works there, not here"));
                            q.keys = None;
                        } else {
                            taken.push((form, format!("the query {:?}", q.name)));
                        }
                    }
                    QueryFile { file, query: Some(q), problem }
                }
                Err(e) => QueryFile { file, query: None, problem: Some(e) },
            })
            .collect()
    }

    /// What does not work, for the host list's warnings.
    pub fn warnings(&self, macros: &[Macro]) -> Vec<String> {
        self.files(macros).into_iter().filter_map(|f| Some(format!("queries/{}.sql: {}", f.file, f.problem?))).collect()
    }

    /// The query that has a shortcut, by name (a macro about to take it asks).
    pub fn with_keys(&self, keys: &str) -> Option<String> {
        let form = keys_form(keys);
        self.files(&[]).into_iter().filter_map(|f| f.query).find(|q| q.keys.as_deref().is_some_and(|k| keys_form(k) == form)).map(|q| q.name)
    }

    /// Writes a query with its settings and returns its file. `old`: the file it was read from,
    /// kept while the name still gives it; renamed otherwise. A name or a shortcut in use is
    /// refused.
    pub fn save(&self, old: Option<&str>, q: &Query, macros: &[Macro]) -> Result<String, String> {
        let q = Query { sql: q.sql.replace("\r\n", "\n").trim_end().to_string(), ..q.clone() };
        check(&q)?;
        self.queries.save(old, &q, |_| {
            let Some(k) = &q.keys else { return Ok(()) };
            let form = keys_form(k);
            let same = |keys: &Option<String>| keys.as_deref().is_some_and(|k| keys_form(k) == form);
            if let Some(m) = macros.iter().find(|m| same(&m.keys)) {
                return Err(format!("{k} is the shortcut of the macro {:?}", m.name));
            }
            // As the list has them: of two files with one shortcut, only the first holds it.
            let mut held = self.files(&[]).into_iter().filter(|f| Some(f.file.as_str()) != old).filter_map(|f| f.query);
            if let Some(x) = held.find(|x| same(&x.keys)) {
                return Err(format!("{k} is the shortcut of the query {:?}", x.name));
            }
            Ok(())
        })
    }

    /// Writes a query's text and leaves its first line as it is. `was`: the text it had when it
    /// was read; false, and nothing written, when the file holds another one now (changed in
    /// another editor or window).
    pub fn save_text(&self, file: &str, sql: &str, was: &str) -> Result<bool, String> {
        let path = self.queries.path(file)?;
        let _w = writing();
        let text = self.queries.text(file)?;
        let now = parse(file, &text)?;
        if now.sql != was.replace("\r\n", "\n").trim_end() {
            return Ok(false);
        }
        let sql = sql.replace("\r\n", "\n").trim_end().to_string();
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        // A text that starts as a first line does would be read as one.
        let (head, body) = match text.starts_with(HEAD) {
            true => (text.split('\n').next().unwrap_or_default().trim_end().to_string() + "\n", sql.clone()),
            false if sql.starts_with(HEAD) => return Err("SQL that starts with --: needs the query's settings first: save it as a new query".into()),
            false => (String::new(), sql.clone()),
        };
        let out = format!("{head}{body}\n");
        if parse(file, &out)? != (Query { sql, ..now }) {
            return Err("the query would not read back as written".into());
        }
        write_small(&path, &out, Query::WHAT)?;
        Ok(true)
    }

    /// Removes a query's file; one already gone is fine.
    pub fn delete(&self, file: &str) -> Result<(), String> {
        self.queries.delete(file)
    }

    /// A folder of the list renamed: the queries for `old` are for `new`; for both when `keep`
    /// (as `macros::Store::rename_group`). A file that does not read is left alone.
    pub fn rename_group(&self, old: &str, new: &str, keep: bool) -> Result<(), String> {
        let _w = writing();
        for f in self.files(&[]) {
            // From the file, not the list: a shortcut taken off there stays in the file.
            let Ok(mut q) = self.queries.read(&f.file) else { continue };
            let Some(at) = q.groups.iter().position(|g| g.eq_ignore_ascii_case(old)) else { continue };
            match q.groups.iter().any(|g| g.eq_ignore_ascii_case(new)) {
                true if keep => continue,
                true => drop(q.groups.remove(at)),
                false if keep => q.groups.push(new.to_string()),
                false => q.groups[at] = new.to_string(),
            }
            // A name with a comma cannot be written here: the query keeps the old one, and says
            // nothing wrong.
            if check(&q).is_ok() {
                write_small(&self.queries.path(&f.file)?, &format(&q), Query::WHAT)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDERS: &str = "--: name=\"Orders of a customer\" word=oc keys=\"Ctrl+Alt+O\" bar engine=postgres groups=Production\n\
        select id from orders where customer_id = {{ask:Customer id}};\n";

    fn store() -> (tempfile::TempDir, Store) {
        let tmp = tempfile::tempdir().unwrap();
        let s = Store::new(tmp.path().into());
        std::fs::create_dir_all(s.dir()).unwrap();
        (tmp, s)
    }

    fn put(s: &Store, file: &str, text: &str) {
        std::fs::write(s.dir().join(format!("{file}.sql")), text).unwrap();
    }

    fn named(name: &str, sql: &str) -> Query {
        Query { name: name.into(), sql: sql.into(), ..Query::default() }
    }

    fn a_macro(name: &str, keys: &str) -> Macro {
        crate::macros::parse_macro(&format!("name = {name:?}\nkeys = {keys:?}\nsteps = [{{ send = 'x' }}]")).unwrap()
    }

    #[test]
    fn the_first_line_holds_the_settings() {
        let q = parse("x", ORDERS).unwrap();
        assert_eq!((q.name.as_str(), q.word.as_deref(), q.keys.as_deref()), ("Orders of a customer", Some("oc"), Some("Ctrl+Alt+O")));
        assert_eq!((q.bar, q.run, q.engine, q.groups.as_slice()), (true, false, Some(Engine::Postgres), &["Production".to_string()][..]));
        assert_eq!(q.sql, "select id from orders where customer_id = {{ask:Customer id}};");
        // Without it: a query named as its file, everywhere. Windows line ends and a BOM are read.
        let q = parse("sizes", "\u{feff}-- the sizes\r\nselect 1\r\n\r\n").unwrap();
        assert_eq!(q, named("sizes", "-- the sizes\nselect 1"));
    }

    #[test]
    fn a_query_reads_back_as_written() {
        let mut q = named("The \"big\" one \\ é", "select 1;\n\n-- end");
        assert_eq!(parse("x", &format(&q)), Ok(q.clone()));
        q.hosts = vec!["shop-*".into(), "db 1".into()];
        q.groups = vec!["Lab two".into()];
        (q.description, q.icon, q.color) = (Some("What it \"is\" for".into()), Some("chart-bar".into()), Some("#aa3355".into()));
        (q.word, q.keys, q.engine, q.bar, q.run) = (Some("big".into()), Some("Cmd+Shift+1".into()), Some(Engine::Sqlite), true, true);
        assert_eq!(parse("x", &format(&q)), Ok(q));
    }

    #[test]
    fn a_broken_file_is_reported_and_the_others_load() {
        let (_t, s) = store();
        put(&s, "a-quote", "--: name=\"never closed\nselect 1");
        put(&s, "b-key", "--: name=x colour=red\nselect 1");
        put(&s, "c-engine", "--: engine=oracle\nselect 1");
        put(&s, "d-empty", "--: name=x\n\n");
        put(&s, "e-keys", "--: keys=P\nselect 1");
        put(&s, "f-word", "--: word=\"two words\"\nselect 1");
        put(&s, "g-flag", "--: bar=maybe\nselect 1");
        std::fs::write(s.dir().join("h-bytes.sql"), b"select '\xff\xfe'").unwrap();
        std::fs::write(s.dir().join("i-huge.sql"), vec![b'x'; 300 * 1024]).unwrap();
        put(&s, "j-icon", "--: icon=../x\nselect 1");
        put(&s, "k-color", "--: color=red\nselect 1");
        put(&s, "good", ORDERS);
        put(&s, "plain", "select 2");
        std::fs::write(s.dir().join("notes.txt"), "not a query").unwrap();
        std::fs::create_dir(s.dir().join("folder.sql")).unwrap();
        let files = s.files(&[]);
        assert_eq!(files.len(), 13);
        for f in &files {
            let good = ["good", "plain"].contains(&f.file.as_str());
            assert_eq!((f.query.is_some(), f.problem.is_none()), (good, good), "{f:?}");
        }
        assert_eq!(s.warnings(&[]).len(), 11);
        assert_eq!(s.warnings(&[])[0], "queries/a-quote.sql: the first line: name: a quote is not closed");
    }

    #[test]
    fn no_key_does_two_things() {
        let (_t, s) = store();
        put(&s, "a", ORDERS);
        put(&s, "b", "--: name=second keys=Option+Control+o\nselect 1");
        put(&s, "c", "--: name=third keys=Ctrl+Alt+M\nselect 1");
        let macros = [a_macro("mine", "alt+ctrl+m")];
        let files = s.files(&macros);
        let keys: Vec<_> = files.iter().map(|f| f.query.as_ref().unwrap().keys.as_deref()).collect();
        assert_eq!(keys, [Some("Ctrl+Alt+O"), None, None]);
        assert!(files[1].problem.as_ref().unwrap().contains("Orders of a customer") && files[2].problem.as_ref().unwrap().contains("mine"), "{files:?}");

        let mut q = named("fourth", "select 4");
        q.keys = Some("Alt+Ctrl+O".into());
        assert!(s.save(None, &q, &macros).unwrap_err().contains("Orders of a customer"));
        q.keys = Some("Ctrl+Option+M".into());
        assert!(s.save(None, &q, &macros).unwrap_err().contains("mine"));
        assert_eq!(s.with_keys("Control+Alt+O").as_deref(), Some("Orders of a customer"));
        assert_eq!(s.with_keys("Ctrl+Alt+Q"), None);
        // Its own shortcut is not in its way.
        let own = files[0].query.clone().unwrap();
        s.save(Some("a"), &own, &macros).unwrap();
    }

    #[test]
    fn it_applies_where_a_macro_would_and_to_its_engine() {
        let q = parse("x", ORDERS).unwrap();
        assert_eq!(q.fit("postgres", "shop", &["production"]), Some(Fit::Group));
        assert_eq!(q.fit("sqlite", "shop", &["Production"]), None);
        assert_eq!(q.fit("postgres", "shop", &["Lab"]), None);
        let q = parse("x", "--: hosts=shop-*,other\nselect 1").unwrap();
        assert_eq!(q.fit("sqlite", "shop-db", &[]), Some(Fit::Host));
        assert_eq!(parse("x", "select 1").unwrap().fit("postgres", "any", &[]), Some(Fit::Everywhere));
    }

    #[test]
    fn saving_names_the_file_and_never_overwrites_another() {
        let (_t, s) = store();
        let a = s.save(None, &named("Slow queries", "select 1\n\n"), &[]).unwrap();
        assert_eq!(a, "slow-queries");
        assert!(s.save(None, &named("Slow queries", "select 2"), &[]).unwrap_err().contains("exists already"));
        assert_eq!(s.save(None, &named("slow  queries!", "select 2"), &[]).unwrap(), "slow-queries-2");
        // Renamed: the old file goes; the name kept: the same file.
        assert_eq!(s.save(Some(&a), &named("Fast ones", "select 1"), &[]).unwrap(), "fast-ones");
        assert_eq!(s.save(Some("fast-ones"), &named("Fast ones", "select 3"), &[]).unwrap(), "fast-ones");
        assert_eq!(s.files(&[]).iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), ["fast-ones", "slow-queries-2"]);
        assert_eq!(s.save(None, &named("数", "select 1"), &[]).unwrap(), "query");
        for bad in ["../x", "a/b", ".hidden", ""] {
            assert!(s.save(Some(bad), &named("n", "select 1"), &[]).is_err() && s.delete(bad).is_err(), "{bad}");
        }
        s.delete("query").unwrap();
        s.delete("query").unwrap();
    }

    #[test]
    fn saving_the_text_keeps_the_first_line_and_what_another_editor_wrote() {
        let (_t, s) = store();
        let head = "--:   bar  name='x'   word=oc";
        put(&s, "a", &format!("{head}\nselect 1\n"));
        assert_eq!(s.save_text("a", "select 2\n", "select 1"), Ok(true));
        assert_eq!(std::fs::read_to_string(s.dir().join("a.sql")).unwrap(), format!("{head}\nselect 2\n"));
        // It holds another text than the tab read: nothing is written.
        assert_eq!(s.save_text("a", "select 3", "select 1"), Ok(false));
        assert_eq!(s.files(&[])[0].query.as_ref().unwrap().sql, "select 2");
        assert!(s.save_text("a", "  \n", "select 2").is_err());
        assert!(s.save_text("gone", "select 1", "").is_err());
        put(&s, "plain", "select 1");
        assert_eq!(s.save_text("plain", "select 9", "select 1"), Ok(true));
        assert!(s.save_text("plain", "--: name=y\nselect 9", "select 9").is_err());
        assert_eq!(std::fs::read_to_string(s.dir().join("plain.sql")).unwrap(), "select 9\n");
    }

    #[test]
    fn a_query_too_long_to_read_again_is_not_written() {
        let (_t, s) = store();
        let most = crate::library::MAX_FILE_BYTES as usize;
        let long = |n: usize| format!("select '{}'", "x".repeat(n));
        assert!(s.save(None, &named("Long", &long(most)), &[]).unwrap_err().contains("256 KB"));
        assert!(s.files(&[]).is_empty());
        // One that was there keeps its text, its file and its name.
        let file = s.save(None, &named("Long", "select 1"), &[]).unwrap();
        assert!(s.save_text(&file, &long(most), "select 1").unwrap_err().contains("256 KB"));
        assert!(s.save(Some(&file), &named("Longer", &long(most)), &[]).unwrap_err().contains("256 KB"));
        assert_eq!(s.files(&[]).iter().map(|f| f.query.as_ref().unwrap().sql.as_str()).collect::<Vec<_>>(), ["select 1"]);
        // Up to there it is written, and read.
        let fits = long(most - 200);
        assert_eq!(s.save_text(&file, &fits, "select 1"), Ok(true));
        assert_eq!(s.files(&[])[0].query.as_ref().unwrap().sql, fits);
    }

    #[test]
    fn a_renamed_folder_takes_its_queries_along() {
        let (_t, s) = store();
        put(&s, "a", ORDERS);
        put(&s, "b", "--: groups=production,Lab\nselect 1");
        put(&s, "broken", "--: groups=Production what=1\nselect 1");
        s.rename_group("Production", "Live", false).unwrap();
        let groups = |s: &Store| s.files(&[]).into_iter().map(|f| f.query.map(|q| q.groups).unwrap_or_default()).collect::<Vec<_>>();
        assert_eq!(groups(&s), [vec!["Live"], vec!["Live", "Lab"], vec![]]);
        assert!(std::fs::read_to_string(s.dir().join("broken.sql")).unwrap().contains("Production"));
        s.rename_group("live", "Shop", true).unwrap();
        assert_eq!(groups(&s)[0], ["Live", "Shop"]);
        s.rename_group("Live", "Shop", false).unwrap();
        assert_eq!(groups(&s)[0], ["Shop"]);
    }
}
