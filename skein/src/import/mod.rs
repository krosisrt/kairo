//! What the separate Skein app (1.1 and 1.2) kept, into the one app (docs/one-app/PLAN.md §10).
//!
//! - **Skein's files are never changed.** They are only read. Its database is copied, log and all,
//!   into a folder of ours and read there, because SQLite writes beside a database it only reads.
//!   Skein must be closed: the caller asks [`crate::control`], and a file that changes while it is
//!   copied stops the import.
//! - **It only adds.** What is here already stays as it is; what was left out is said, by name.
//! - **Passwords** are taken one by one ([`take_secret`]), since macOS asks for each.
//! - Not taken: open tabs, layout, page preferences, the histories, and `[app]` but for the pinned
//!   hosts and the download folder. Leave to write the ssh config is given again, here.

mod files;
mod tables;

use crate::store::{self, Store as Hosts};
use crate::{macros, queries, rules, secrets, settings, tunnels};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Skein's folders. Its keychain is the caller's: see [`take_secret`].
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub data: PathBuf,
    pub logs: PathBuf,
}

/// Where it goes.
#[derive(Clone, Debug)]
pub struct Target {
    pub data: PathBuf,
    pub schemes: PathBuf,
    pub themes: PathBuf,
}

/// One kind of thing after the import.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Part {
    pub added: usize,
    /// Here already, and the same.
    pub same: usize,
    /// Left out, each with its name and why.
    pub left: Vec<String>,
}

/// What there is to take.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Found {
    pub hosts: usize,
    /// The macros that are not Skein's own starter ones as they came.
    pub macros: usize,
    pub aliases: usize,
    pub queries: usize,
    pub tunnels: usize,
    pub rules: usize,
    pub themes: usize,
    pub logs: usize,
    pub log_bytes: u64,
    pub secrets: Vec<Secret>,
    /// Files that do not read.
    pub problems: Vec<String>,
}

/// The name of a keychain entry something of Skein's uses, and what.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Secret {
    pub name: String,
    pub uses: Vec<String>,
}

/// What the user ticked. Hosts come with their folders, settings and pins, macros with the aliases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Take {
    pub hosts: bool,
    pub macros: bool,
    pub queries: bool,
    pub tunnels: bool,
    pub rules: bool,
    pub themes: bool,
    pub logs: bool,
}

/// Each kind that was ticked. One that failed as a whole says so in its `left`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Report {
    pub hosts: Option<Part>,
    pub settings: Option<Part>,
    pub macros: Option<Part>,
    pub aliases: Option<Part>,
    pub queries: Option<Part>,
    pub tunnels: Option<Part>,
    pub rules: Option<Part>,
    pub themes: Option<Part>,
    pub logs: Option<Part>,
}

impl Source {
    /// Whether Skein was ever used here: a folder with one of its two main files.
    pub fn exists(&self) -> bool {
        self.db().is_file() || self.settings().is_file()
    }

    fn db(&self) -> PathBuf {
        self.data.join(store::FILE)
    }

    fn settings(&self) -> PathBuf {
        self.data.join("hosts.toml")
    }

    fn macros(&self) -> macros::Store {
        macros::Store::new(self.data.clone())
    }

    fn queries(&self) -> queries::Store {
        queries::Store::new(self.data.clone())
    }
}

/// Reads all of it and changes nothing. `scratch`: a folder of ours for the copy of the database.
pub fn find(from: &Source, scratch: &Path) -> Result<Found, String> {
    let mut out = Found::default();
    let copy = Copied::of(from, scratch)?;
    if let Some(hosts) = &copy.hosts {
        out.hosts = hosts.list()?.len();
    }
    if let Err(e) = settings::Settings::load(&from.settings()) {
        out.problems.push(file_problem("hosts.toml", &e));
    }
    let starter = macros::starter();
    let own = from.macros().load();
    out.macros = own.macros.iter().filter(|m| !starter.contains(m)).count();
    out.aliases = own.aliases.len();
    out.problems.extend(own.warnings);
    if from.macros().legacy_path().exists() {
        out.problems.push("macros.toml is from an older Skein, and its macros are not taken: open Skein once, close it, and look again".into());
    }
    for q in from.queries().files(&[]) {
        match q.query {
            Some(_) => out.queries += 1,
            None => out.problems.push(format!("queries/{}.sql: {}", q.file, q.problem.unwrap_or_default())),
        }
    }
    let (list, problem) = tunnels::load(&from.data.join("tunnels.toml"));
    out.tunnels = list.len();
    out.problems.extend(problem);
    let sets = rules::load(&from.data.join("highlight.toml"));
    out.rules = sets.sets.iter().filter(|s| s.origin != rules::Origin::Builtin).count();
    out.problems.extend(sets.warnings.iter().map(|w| file_problem("highlight.toml", w)));
    out.themes = files::looks(&from.data.join("schemes")).len() + files::looks(&from.data.join("themes")).len();
    (out.logs, out.log_bytes) = files::logs_size(&from.logs);
    out.secrets = secret_names(from, copy.hosts.as_ref())?;
    Ok(out)
}

/// Takes what is ticked. `hosts`: our own store, synced with the ssh config just before.
pub fn take(from: &Source, to: &Target, hosts: &Hosts, what: Take) -> Result<Report, String> {
    let mut out = Report::default();
    // Names that are another host's here: nothing filed under them may land on it.
    let mut others = HashSet::new();
    if what.hosts || what.tunnels {
        let copy = Copied::of(from, &to.data)?;
        if let Some(theirs) = &copy.hosts {
            if what.hosts {
                let taken = hosts.take_from(theirs)?;
                others = taken.left;
                // What Skein still says of a host it had no more is not said of ours of that name.
                let had: HashSet<String> = theirs.list()?.into_iter().map(|c| c.name).collect();
                others.extend(hosts.list()?.into_iter().map(|c| c.name).filter(|n| !had.contains(n)));
                out.hosts = Some(taken.part);
            } else {
                for c in theirs.list()? {
                    // A tunnel goes by its host's name: it needs that host, and the same one.
                    let same = hosts.by_name(&c.name)?.is_some_and(|h| h.id == c.id || (h.kind == "ssh" && c.kind == "ssh" && h.owner != store::Owner::Skein && c.owner != store::Owner::Skein));
                    if !same {
                        others.insert(c.name);
                    }
                }
            }
        }
    }
    if what.hosts {
        out.settings = Some(whole("hosts.toml", tables::settings(&from.settings(), &to.data.join("hosts.toml"), &others)));
    }
    if what.macros {
        let mine = macros::Store::new(to.data.clone());
        out.macros = Some(files::macros(&from.macros(), &mine));
        out.aliases = Some(whole("aliases.toml", files::aliases(&from.macros(), &mine)));
    }
    if what.queries {
        out.queries = Some(files::queries(&from.queries(), &queries::Store::new(to.data.clone())));
    }
    if what.tunnels {
        let file = "tunnels.toml";
        out.tunnels = Some(whole(file, files::tunnels(&from.data.join(file), &to.data.join(file), &others)));
    }
    if what.rules {
        let file = "highlight.toml";
        out.rules = Some(whole(file, tables::rules(&from.data.join(file), &to.data.join(file))));
    }
    if what.themes {
        let mut part = files::take_looks(&from.data.join("schemes"), &to.schemes, "colour scheme");
        let more = files::take_looks(&from.data.join("themes"), &to.themes, "theme");
        part.added += more.added;
        part.same += more.same;
        part.left.extend(more.left);
        out.themes = Some(part);
    }
    if what.logs {
        out.logs = Some(take_logs(from, to));
    }
    Ok(out)
}

/// The logs alone: they can be many, and need no store.
pub fn take_logs(from: &Source, to: &Target) -> Part {
    files::logs(&from.logs, &to.data.join("logs"))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TakenSecret {
    Taken,
    /// Kairo has one of that name: Skein's was not even read.
    Here,
    /// Skein's keychain has none of that name.
    None,
}

/// One password. `read`: Skein's keychain, which can only be read: macOS asks the user there, and
/// a no is an error.
pub fn take_secret(read: impl Fn(&str) -> Result<Option<String>, String>, to: &dyn secrets::Store, name: &str) -> Result<TakenSecret, String> {
    if to.get(name)?.is_some() {
        return Ok(TakenSecret::Here);
    }
    match read(name)?.filter(|v| !v.is_empty()) {
        Some(v) => to.set(name, &v).map(|()| TakenSecret::Taken),
        None => Ok(TakenSecret::None),
    }
}

/// The keychain names Skein's hosts, macros, aliases and settings use. The keychain is not asked.
fn secret_names(from: &Source, hosts: Option<&Hosts>) -> Result<Vec<Secret>, String> {
    let mut all: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut add = |name: &str, used: String| {
        if macros::is_secret_name(name) {
            let uses = all.entry(name.to_string()).or_default();
            if !uses.contains(&used) {
                uses.push(used);
            }
        }
    };
    for (host, name) in hosts.map(|h| h.credentials("password")).transpose()?.unwrap_or_default() {
        add(&name, host);
    }
    let s = settings::Settings::load(&from.settings()).unwrap_or_default();
    let layers = std::iter::once(("every host".to_string(), &s.defaults))
        .chain(s.groups.iter().map(|(n, g)| (format!("group {n}"), &g.layer)))
        .chain(s.hosts.iter().map(|(n, l)| (n.clone(), l)));
    for (who, layer) in layers {
        if let Some(name) = &layer.login_secret {
            add(name, who.clone());
        }
        for name in layer.startup.iter().flatten().flat_map(|t| named_in(t)) {
            add(name, who.clone());
        }
    }
    let macros = from.macros();
    for f in macros.files() {
        let text = macros.folder().text(&f.file).unwrap_or_default();
        for name in named_in(&text) {
            add(name, format!("macro {}", f.item.as_ref().map_or(f.file.as_str(), |m| m.name.as_str())));
        }
    }
    for a in macros.load().aliases {
        for name in named_in(&a.expansion) {
            add(name, format!("alias {}", a.name));
        }
    }
    Ok(all.into_iter().map(|(name, uses)| Secret { name, uses }).collect())
}

/// Each `{{secret:name}}` in a text.
fn named_in(text: &str) -> impl Iterator<Item = &str> {
    text.split("{{secret:").skip(1).filter_map(|t| t.split_once("}}").map(|(name, _)| name))
}

/// A kind that could not be taken at all is one line in the report, and the others go on.
fn whole(file: &str, part: Result<Part, String>) -> Part {
    part.unwrap_or_else(|e| Part { left: vec![file_problem(file, &e)], ..Part::default() })
}

fn file_problem(file: &str, e: &str) -> String {
    if e.contains(file) { e.to_string() } else { format!("{file}: {e}") }
}

/// Skein's database, copied to be read. The copy goes when this does.
struct Copied {
    /// None: there is no database. Before `_dir`, so it is closed first.
    hosts: Option<Hosts>,
    _dir: Scratch,
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Copied {
    fn of(from: &Source, scratch: &Path) -> Result<Copied, String> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = Scratch(scratch.join(format!(".skein-{}-{n}", std::process::id())));
        let source = from.db();
        if !source.is_file() {
            return Ok(Copied { hosts: None, _dir: dir });
        }
        files::private_dir(&dir.0).map_err(|e| e.to_string())?;
        // What was not yet written into the database is in the log beside it, after a crash.
        let wal = PathBuf::from(format!("{}-wal", source.display()));
        let state = || [&source, &wal].map(|p| std::fs::metadata(p).ok().map(|m| (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH))));
        let before = state();
        let copy = dir.0.join(store::FILE);
        files::copy_private(&source, &copy).map_err(|e| format!("Skein's hosts could not be read: {e}"))?;
        if before[1].is_some() {
            files::copy_private(&wal, &dir.0.join(format!("{}-wal", store::FILE))).map_err(|e| format!("Skein's hosts could not be read: {e}"))?;
        }
        if state() != before {
            return Err("Skein's files are changing: close Skein, then try again".into());
        }
        let (hosts, _) = Hosts::open(&copy)?;
        Ok(Copied { hosts: Some(hosts), _dir: dir })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::{MemoryStore, Store as _};

    #[test]
    fn names_in_a_text() {
        assert_eq!(named_in("a {{secret:x}} {{ask:B}} {{secret:y.z}}\n{{secret:open").collect::<Vec<_>>(), ["x", "y.z"]);
    }

    #[test]
    fn a_password_is_taken_once_and_never_replaces_one() {
        let (old, new) = (MemoryStore::default(), MemoryStore::default());
        old.set("nas", "1").unwrap();
        let read = |n: &str| old.get(n);
        assert_eq!(take_secret(read, &new, "nas"), Ok(TakenSecret::Taken));
        assert_eq!(new.get("nas").unwrap().as_deref(), Some("1"));
        old.set("nas", "2").unwrap();
        // Not even read: macOS would ask for nothing.
        assert_eq!(take_secret(|_| panic!("read"), &new, "nas"), Ok(TakenSecret::Here));
        assert_eq!(take_secret(read, &new, "gone"), Ok(TakenSecret::None));
        assert_eq!(take_secret(|_| Err("the user said no".into()), &new, "db"), Err("the user said no".into()));
        assert_eq!(new.get("db").unwrap(), None);
    }
}
