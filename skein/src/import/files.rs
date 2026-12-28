//! The kinds kept as one file each, or as a list that is written whole.

use super::Part;
use crate::settings::write_private;
use crate::{library, macros, queries, tunnels};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

/// A scheme or a theme is a few kilobytes: anything much larger is not one.
const MAX_LOOK_BYTES: u64 = 64 * 1024;

/// `<base>.<ext>` in `dir`, or `<base>-2`, `-3`… The disk is asked, as macOS takes `A` for `a`.
fn free(dir: &Path, base: &str, ext: &str) -> PathBuf {
    (1..)
        .map(|n| dir.join(if n == 1 { format!("{base}.{ext}") } else { format!("{base}-{n}.{ext}") }))
        .find(|p| !p.exists())
        .expect("a free name")
}

/// Each file as it is written, comments and all. A starter macro nobody changed here gives way to
/// the user's own version of it.
pub fn macros(from: &macros::Store, to: &macros::Store) -> Part {
    let (mut out, starter, mine) = (Part::default(), macros::starter(), to.files());
    let mut seen = HashSet::new();
    for f in from.files() {
        let Some(m) = f.item else {
            out.left.push(format!("macros/{}.toml: {}", f.file, f.problem.unwrap_or_default()));
            continue;
        };
        if !seen.insert(m.name.clone()) {
            out.left.push(format!("{}: Skein has two macros of that name, and used the first", m.name));
            continue;
        }
        let here = mine.iter().find(|x| x.item.as_ref().is_some_and(|x| x.name == m.name));
        let path = match here.map(|x| (x, x.item.as_ref())) {
            Some((_, Some(x))) if *x == m => {
                out.same += 1;
                continue;
            }
            Some((file, Some(x))) if starter.contains(x) => to.macros_dir().join(format!("{}.toml", file.file)),
            Some(_) => {
                out.left.push(format!("{}: Kairo has another macro of that name", m.name));
                continue;
            }
            None => free(&to.macros_dir(), &f.file, "toml"),
        };
        match from.folder().text(&f.file).and_then(|text| write_private(&path, &text)) {
            Ok(()) => out.added += 1,
            Err(e) => out.left.push(format!("{}: {e}", m.name)),
        }
    }
    out
}

pub fn aliases(from: &macros::Store, to: &macros::Store) -> Result<Part, String> {
    let mut out = Part::default();
    let theirs = from.load().aliases;
    // One that does not read is never written over.
    let mut mine = match std::fs::read_to_string(to.aliases_path()) {
        Ok(t) => macros::parse(&t).map_err(|e| format!("Kairo's own does not read: {e}"))?.aliases,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.to_string()),
    };
    for a in theirs {
        match mine.iter().find(|x| x.name == a.name && x.hosts == a.hosts && x.groups == a.groups) {
            Some(x) if *x == a => out.same += 1,
            Some(_) => out.left.push(format!("{}: Kairo has another alias of that name", a.name)),
            None => {
                mine.push(a);
                out.added += 1;
            }
        }
    }
    if out.added > 0 {
        to.save_aliases(&mine)?;
    }
    Ok(out)
}

pub fn queries(from: &queries::Store, to: &queries::Store) -> Part {
    let (mut out, mine) = (Part::default(), to.files(&[]));
    for f in from.files(&[]) {
        let Some(q) = f.query else {
            out.left.push(format!("queries/{}.sql: {}", f.file, f.problem.unwrap_or_default()));
            continue;
        };
        // `files` takes a key two queries have off the second, so compare without it.
        let form = |q: &queries::Query| queries::Query { keys: None, ..q.clone() };
        match mine.iter().filter_map(|x| x.query.as_ref()).find(|x| x.name == q.name) {
            Some(x) if form(x) == form(&q) => out.same += 1,
            Some(_) => out.left.push(format!("{}: Kairo has another query of that name", q.name)),
            None => {
                let text = library::read_small(&from.dir().join(format!("{}.sql", f.file)));
                match text.and_then(|t| write_private(&free(to.dir(), &f.file, "sql"), &t)) {
                    Ok(()) => out.added += 1,
                    Err(e) => out.left.push(format!("{}: {e}", q.name)),
                }
            }
        }
    }
    out
}

/// `others`: names that are another host's here.
pub fn tunnels(from: &Path, to: &Path, others: &HashSet<String>) -> Result<Part, String> {
    let mut out = Part::default();
    let _alone = tunnels::alone();
    let (theirs, _) = tunnels::load(from);
    let (mut mine, problem) = tunnels::load(to);
    if let Some(p) = problem {
        return Err(format!("Kairo's own does not read: {p}"));
    }
    for t in theirs {
        let called = format!("{} on {}", t.name, t.host);
        if others.contains(&t.host) {
            out.left.push(format!("{called}: its host was not taken"));
        } else if let Err(e) = t.forward() {
            out.left.push(format!("{called}: {e}"));
        } else {
            match mine.iter().find(|x| x.host == t.host && x.name == t.name) {
                Some(x) if *x == t => out.same += 1,
                Some(_) => out.left.push(format!("{called}: Kairo has another tunnel of that name")),
                None => {
                    mine.push(t);
                    out.added += 1;
                }
            }
        }
    }
    if out.added > 0 {
        tunnels::save(to, &mine)?;
    }
    Ok(out)
}

/// The files of a folder of schemes or themes that can be one, by name.
pub fn looks(dir: &Path) -> Vec<(String, PathBuf)> {
    let ok = |id: &str| id.len() <= 64 && !id.starts_with('-') && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| Some((e.file_name().to_str()?.strip_suffix(".toml")?.to_string(), e.path())))
                .filter(|(id, path)| !id.is_empty() && ok(id) && std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_LOOK_BYTES))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Hosts name a scheme by its file, so a file keeps its name or is left out.
pub fn take_looks(from: &Path, to: &Path, what: &str) -> Part {
    let mut out = Part::default();
    for (id, path) in looks(from) {
        let copy = || -> Result<Option<bool>, String> {
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let here = to.join(format!("{id}.toml"));
            match std::fs::read_to_string(&here) {
                Ok(t) => Ok(Some(t == text)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => write_private(&here, &text).map(|()| None),
                Err(e) => Err(e.to_string()),
            }
        };
        match copy() {
            Ok(None) => out.added += 1,
            Ok(Some(true)) => out.same += 1,
            Ok(Some(false)) => out.left.push(format!("{id}: Kairo has another {what} of that name")),
            Err(e) => out.left.push(format!("{id}: {e}")),
        }
    }
    out
}

/// Every log: a folder a host, its files in it. Links are not followed.
fn log_files(root: &Path) -> Vec<(PathBuf, u64)> {
    let list = |dir: &Path| std::fs::read_dir(dir).map(|d| d.flatten().collect::<Vec<_>>()).unwrap_or_default();
    let mut out = Vec::new();
    for host in list(root).into_iter().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        for f in list(&host.path()) {
            if let Some(m) = f.metadata().ok().filter(|m| m.is_file()) {
                out.push((Path::new(&host.file_name()).join(f.file_name()), m.len()));
            }
        }
    }
    out.sort();
    out
}

pub fn logs_size(root: &Path) -> (usize, u64) {
    let files = log_files(root);
    (files.len(), files.iter().map(|(_, n)| n).sum())
}

pub fn logs(from: &Path, to: &Path) -> Part {
    let mut out = Part::default();
    for (file, bytes) in log_files(from) {
        let here = to.join(&file);
        match std::fs::symlink_metadata(&here) {
            // Named by host and second: the same length is the same log.
            Ok(m) if m.len() == bytes => out.same += 1,
            Ok(_) => out.left.push(format!("{}: Kairo has another log of that name", file.display())),
            Err(_) => {
                let copied = here.parent().ok_or_else(|| io::Error::other("no folder")).and_then(private_dir).and_then(|()| copy_private(&from.join(&file), &here));
                match copied {
                    Ok(()) => out.added += 1,
                    Err(e) => {
                        out.left.push(format!("{}: {e}", file.display()));
                        // The next one would not fit either.
                        if e.kind() == io::ErrorKind::StorageFull {
                            out.left.push("The disk is full: the logs after this one were not copied".into());
                            break;
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn private_dir(dir: &Path) -> io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

/// A copy for this user alone, with the time of the first: the logs are listed, and cleared, by it.
/// Under another name until it is whole.
pub fn copy_private(from: &Path, to: &Path) -> io::Result<()> {
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    let part = to.with_file_name(name);
    let copy = || -> io::Result<()> {
        let mut source = std::fs::File::open(from)?;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut out = o.open(&part)?;
        io::copy(&mut source, &mut out)?;
        out.set_modified(source.metadata()?.modified()?)?;
        std::fs::rename(&part, to)
    };
    copy().inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })
}
