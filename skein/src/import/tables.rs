//! hosts.toml and highlight.toml: Skein's tables into ours, comments included.

use super::Part;
use crate::rules;
use crate::settings::{self, top_table, write_private, Settings};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use toml_edit::{DocumentMut, Item, Table};

pub(super) fn read(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn parse(text: &str) -> Result<DocumentMut, String> {
    text.parse().map_err(|e: toml_edit::TomlError| e.to_string())
}

/// A table keeps the place it had in its own file, which says nothing in another: without one it
/// is written where it was added.
fn unplaced(mut item: Item) -> Item {
    fn clear(t: &mut Table) {
        t.set_position(None);
        for (_, i) in t.iter_mut() {
            match i {
                Item::Table(t) => clear(t),
                Item::ArrayOfTables(a) => a.iter_mut().for_each(clear),
                _ => {}
            }
        }
    }
    match &mut item {
        Item::Table(t) => clear(t),
        Item::ArrayOfTables(a) => a.iter_mut().for_each(clear),
        _ => {}
    }
    item
}

/// Adds the keys `mine` does not have, tables inside tables too. Returns whether it added any;
/// a key both have with two values goes into `left`.
fn fill(mine: &mut Item, theirs: &Item, at: &str, left: &mut Vec<String>) -> bool {
    let (Some(mine), Some(theirs)) = (mine.as_table_like_mut(), theirs.as_table_like()) else { return false };
    let mut added = false;
    for (key, value) in theirs.iter() {
        match mine.get_mut(key) {
            None => {
                mine.insert(key, unplaced(value.clone()));
                added = true;
            }
            Some(here) if here.is_table_like() && value.is_table_like() => added |= fill(here, value, &format!("{at}.{key}"), left),
            Some(here) => {
                let form = |i: &Item| i.to_string().trim().to_string();
                if form(here) != form(value) {
                    left.push(format!("{at}, {key}: Kairo's own value stays"));
                }
            }
        }
    }
    added
}

/// `[defaults]`, `[group.*]`, `[host.*]`, and of `[app]` the pinned hosts and the download folder.
/// One counts as one, whatever it holds. `others`: names that are another host's here; `own`: the hosts here,
/// whose login and "run without asking" are not for the file, and whether something of that was added.
pub fn settings(from: &Path, to: &Path, others: &HashSet<String>, own: &HashMap<String, bool>) -> Result<Part, String> {
    let theirs_text = read(from)?;
    let theirs = Settings::parse(&theirs_text)?;
    let source = parse(&theirs_text)?;
    let mine_text = read(to)?;
    let mine = Settings::parse(&mine_text).map_err(|e| format!("Kairo's own does not read: {e}"))?;
    let mut doc = parse(&mine_text)?;
    let mut out = Part::default();

    let mut pinned = mine.app.pinned.clone();
    pinned.extend(theirs.app.pinned.iter().filter(|a| !others.contains(*a) && !mine.app.pinned.contains(a)).cloned());
    pinned.truncate(settings::MAX_PINNED);
    if pinned != mine.app.pinned {
        top_table(&mut doc, "app")?.insert("pinned", toml_edit::value(pinned.iter().map(String::as_str).collect::<toml_edit::Array>()));
    }
    if let (Some(dir), None) = (&theirs.app.download_dir, &mine.app.download_dir) {
        top_table(&mut doc, "app")?.insert("download_dir", toml_edit::value(dir.as_str()));
    }

    if let Some(defaults) = source.get("defaults") {
        let mut item = Item::Table(std::mem::take(top_table(&mut doc, "defaults")?));
        let added = fill(&mut item, defaults, "Every host", &mut out.left);
        count(&mut out, added);
        if let Item::Table(t) = item {
            *top_table(&mut doc, "defaults")? = t;
        }
        if doc.get("defaults").and_then(Item::as_table).is_some_and(Table::is_empty) {
            doc.remove("defaults");
        }
    }
    for (kind, called) in [("group", "Folder "), ("host", "")] {
        let Some(tables) = source.get(kind).and_then(Item::as_table_like) else { continue };
        for (name, item) in tables.iter() {
            if kind == "host" && others.contains(name) {
                out.left.push(format!("{name}: its settings, as the host was not taken"));
                continue;
            }
            let mut item = item.clone();
            let own = own.get(name).filter(|_| kind == "host");
            if let (Some(_), Some(t)) = (own, item.as_table_like_mut()) {
                for k in settings::ITS_OWN {
                    t.remove(k);
                }
                if t.is_empty() {
                    count(&mut out, own == Some(&true));
                    continue;
                }
            }
            let here = doc.entry(kind).or_insert_with(|| {
                let mut t = Table::new();
                t.set_implicit(true);
                Item::Table(t)
            });
            let here = here.as_table_like_mut().ok_or_else(|| format!("Kairo's own [{kind}] is not a table"))?;
            // A group's name is the same in any case, and twice it would apply twice.
            let key = here.iter().map(|(k, _)| k.to_string()).find(|k| k == name || (kind == "group" && k.eq_ignore_ascii_case(name)));
            let added = match key.as_deref().and_then(|k| here.get_mut(k)) {
                Some(mine) => fill(mine, &item, &format!("{called}{name}"), &mut out.left),
                None => {
                    here.insert(name, unplaced(item.clone()));
                    true
                }
            };
            count(&mut out, added || own == Some(&true));
        }
    }

    let text = doc.to_string();
    if text != mine_text && !text.trim().is_empty() {
        Settings::parse(&text)?;
        write_private(to, &text)?;
    }
    Ok(out)
}

fn count(out: &mut Part, added: bool) {
    if added {
        out.added += 1;
    } else {
        out.same += 1;
    }
}

/// The highlight sets the user changed or made.
pub fn rules(from: &Path, to: &Path) -> Result<Part, String> {
    let mut out = Part::default();
    let source = parse(&read(from)?)?;
    let mine_text = read(to)?;
    let mut doc = parse(&mine_text).map_err(|e| format!("Kairo's own does not read: {e}"))?;
    let (theirs, mine) = (rules::load(from), rules::load(to));
    for set in theirs.sets.iter().filter(|s| s.origin != rules::Origin::Builtin) {
        match mine.get(&set.name).filter(|s| s.origin != rules::Origin::Builtin) {
            Some(s) if s.rules == set.rules => out.same += 1,
            Some(_) => out.left.push(format!("{}: Kairo has another set of that name", set.name)),
            None => {
                let Some(item) = source.get("set").and_then(|s| s.get(&set.name)) else { continue };
                let sets = doc.entry("set").or_insert_with(|| {
                    let mut t = Table::new();
                    t.set_implicit(true);
                    Item::Table(t)
                });
                sets.as_table_like_mut().ok_or("Kairo's own [set] is not a table")?.insert(&set.name, unplaced(item.clone()));
                out.added += 1;
            }
        }
    }
    if out.added > 0 {
        write_private(to, &doc.to_string())?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn merged(mine: &str, theirs: &str, others: &[&str]) -> (String, Part) {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from.toml"), dir.path().join("hosts.toml"));
        std::fs::write(&from, theirs).unwrap();
        if !mine.is_empty() {
            std::fs::write(&to, mine).unwrap();
        }
        let part = settings(&from, &to, &others.iter().map(|s| s.to_string()).collect(), &HashMap::new()).unwrap();
        assert_eq!(std::fs::read_to_string(&from).unwrap(), theirs);
        (std::fs::read_to_string(&to).unwrap_or_default(), part)
    }

    const THEIRS: &str = "# Mine\n[app]\nssh_config_writes = true\naccent = \"#112233\"\npinned = [\"web1\", \"nas\"]\ndownload_dir = \"/d\"\n\n[defaults]\nfont_size = 14\n\n[defaults.terminal]\ndark = \"mine-dark\"\n\n# The careful ones\n[group.Prod]\nwarn = true\n\n[host.\"web1\"]\nlog = true\n\n[host.\"nas\"]\nlogin_secret = \"login-nas\"\n";

    #[test]
    fn all_of_it_into_an_empty_one() {
        let (text, part) = merged("", THEIRS, &[]);
        let s = Settings::parse(&text).unwrap();
        assert_eq!((s.app.ssh_config_writes, s.app.accent.is_none(), s.app.pinned.len()), (false, true, 2));
        assert_eq!(s.app.download_dir.as_deref(), Some("/d"));
        assert_eq!(s.defaults.font_size, Some(14));
        assert_eq!(s.defaults.terminal.unwrap().dark.as_deref(), Some("mine-dark"));
        assert_eq!(s.hosts["nas"].login_secret.as_deref(), Some("login-nas"));
        assert!(text.contains("# The careful ones\n[group.Prod]"), "{text}");
        assert_eq!(part, Part { added: 4, same: 0, left: vec![] });
        // Again: nothing to do.
        let (again, part) = merged(&text, THEIRS, &[]);
        assert_eq!(again, text);
        assert_eq!(part, Part { added: 0, same: 4, left: vec![] });
    }

    #[test]
    fn what_is_here_stays() {
        let mine = "[app]\nssh_config_writes = false\npinned = [\"db\"]\n\n[defaults]\nfont_size = 12\n\n[group.prod]\ntab_color = \"#ff0000\"\n\n[host.web1]\nlog = false\n";
        let (text, part) = merged(mine, THEIRS, &["nas"]);
        let s = Settings::parse(&text).unwrap();
        assert_eq!(s.app.pinned, ["db", "web1"]);
        assert_eq!((s.defaults.font_size, s.hosts["web1"].log), (Some(12), Some(false)));
        assert_eq!(s.groups.len(), 1, "{text}");
        assert_eq!((s.groups[0].1.layer.warn, s.groups[0].1.layer.tab_color.as_deref()), (Some(true), Some("#ff0000")));
        assert!(!s.hosts.contains_key("nas"));
        assert_eq!(part.left, ["Every host, font_size: Kairo's own value stays", "web1, log: Kairo's own value stays", "nas: its settings, as the host was not taken"]);
    }

    #[test]
    fn one_that_does_not_read_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from.toml"), dir.path().join("hosts.toml"));
        std::fs::write(&from, THEIRS).unwrap();
        std::fs::write(&to, "[host.\n").unwrap();
        assert!(settings(&from, &to, &HashSet::new(), &HashMap::new()).unwrap_err().contains("Kairo's own"));
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "[host.\n");
    }
}
