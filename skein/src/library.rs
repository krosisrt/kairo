//! What macros and saved queries have in common (docs/commands/PROPOSAL.md; owner, 2026-12-27): a
//! folder with one file each, and how one looks in the list and on a bar. What a file holds is
//! `macros.rs` and `queries.rs`.

use std::collections::HashSet;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Such a file is a few hundred bytes; anything much larger is not one: neither read nor written.
pub(crate) const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_FILES: usize = 1000;

/// Every write of both kinds takes this, so two never interleave.
static WRITE: Mutex<()> = Mutex::new(());

pub(crate) fn writing() -> MutexGuard<'static, ()> {
    WRITE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A macro or a query: one file of its folder.
pub trait Item: Clone + PartialEq {
    /// In words, and the file name of one whose name leaves nothing to make one of.
    const WHAT: &'static str;
    const FOLDER: &'static str;
    /// With its dot.
    const EXTENSION: &'static str;
    fn name(&self) -> &str;
    /// A file's text, checked. `file`: its name without the extension.
    fn read(file: &str, text: &str) -> Result<Self, String>;
    fn write(&self) -> String;
}

/// The folder of one kind, in the data folder.
#[derive(Clone, Debug)]
pub struct Folder<T> {
    dir: PathBuf,
    kind: PhantomData<fn() -> T>,
}

impl<T: Item> Folder<T> {
    /// `data`: the folder of hosts.toml.
    pub fn new(data: &Path) -> Self {
        Self { dir: data.join(T::FOLDER), kind: PhantomData }
    }

    pub fn dir(&self) -> &PathBuf {
        &self.dir
    }

    pub fn path(&self, file: &str) -> Result<PathBuf, String> {
        if !valid_file(file) {
            return Err(format!("{file:?} is not a {} file name", T::WHAT));
        }
        Ok(self.dir.join(format!("{file}{}", T::EXTENSION)))
    }

    /// The file's text, as kept (Export).
    pub fn text(&self, file: &str) -> Result<String, String> {
        read_small(&self.path(file)?)
    }

    pub fn read(&self, file: &str) -> Result<T, String> {
        T::read(file, &self.text(file)?)
    }

    /// Every file by name, with what it holds or why it was not read.
    pub fn files(&self) -> Vec<(String, Result<T, String>)> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(T::EXTENSION)).map(str::to_string))
            .filter(|n| valid_file(n))
            .collect();
        names.sort();
        names.truncate(MAX_FILES);
        names.into_iter().map(|f| (f.clone(), self.read(&f))).collect()
    }

    /// Writes one and returns its file. `old`: the file it was read from, kept while the name still
    /// gives it; renamed otherwise. A name in use is refused, and what `check` says of the others.
    pub fn save(&self, old: Option<&str>, item: &T, check: impl FnOnce(&[T]) -> Result<(), String>) -> Result<String, String> {
        if let Some(o) = old {
            self.path(o)?;
        }
        let _w = writing();
        let (names, found): (HashSet<String>, Vec<_>) = self.files().into_iter().filter(|(f, _)| Some(f.as_str()) != old).unzip();
        let others: Vec<T> = found.into_iter().flatten().collect();
        if others.iter().any(|x| x.name() == item.name()) {
            return Err(format!("a {} named {:?} exists already", T::WHAT, item.name()));
        }
        check(&others)?;
        let base = slug(item.name(), T::WHAT);
        let file = match old {
            Some(o) if o == base || o.strip_prefix(&base).and_then(|r| r.strip_prefix('-')).is_some_and(|n| n.parse::<u32>().is_ok()) => o.to_string(),
            _ => unique(&base, &names),
        };
        let text = item.write();
        if T::read(&file, &text).as_ref() != Ok(item) {
            return Err(format!("the {} would not read back as written", T::WHAT));
        }
        write_small(&self.path(&file)?, &text, T::WHAT)?;
        if let Some(o) = old.filter(|o| *o != file) {
            remove(&self.path(o)?)?;
        }
        Ok(file)
    }

    /// Removes a file; one already gone is fine.
    pub fn delete(&self, file: &str) -> Result<(), String> {
        let path = self.path(file)?;
        let _w = writing();
        remove(&path)
    }

    /// A name nothing here has: the one wanted, or with " 2", " 3"… (Import).
    pub fn free_name(&self, wanted: &str) -> String {
        let taken: HashSet<String> = self.files().into_iter().filter_map(|(_, t)| Some(t.ok()?.name().to_string())).collect();
        (1..).map(|n| if n == 1 { wanted.to_string() } else { format!("{wanted} {n}") }).find(|n| !taken.contains(n)).expect("a free name")
    }
}

/// How one looks, and its line of explanation: what is wrong with it.
pub fn check_look(description: Option<&str>, icon: Option<&str>, color: Option<&str>) -> Result<(), String> {
    if description.is_some_and(|d| d.chars().any(char::is_control) || d.chars().count() > 200) {
        return Err("description must be one line of at most 200 characters".into());
    }
    if let Some(i) = icon.filter(|i| !crate::sshconfig::is_icon_name(i)) {
        return Err(format!("icon {i:?} is not an icon's name (lower-case letters, digits, -)"));
    }
    if let Some(c) = color.filter(|c| !crate::sshconfig::is_hex_colour(c)) {
        return Err(format!("color {c:?} is not #rrggbb"));
    }
    Ok(())
}

/// A file name the store made or accepts: no folder, nothing hidden, so it can never name a path
/// outside its folder.
pub fn valid_file(file: &str) -> bool {
    !file.is_empty()
        && file.len() <= 128
        && !file.starts_with('.')
        && !file.chars().any(|c| matches!(c, '/' | '\\' | '\0' | ':'))
}

/// A file name from a name: lower-case letters and digits, `-` for the rest; `none` when nothing is
/// left of it.
pub fn slug(name: &str, none: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-');
    let out: String = out.chars().take(48).collect();
    let out = out.trim_end_matches('-');
    if out.is_empty() { none.to_string() } else { out.to_string() }
}

/// `base`, or `base-2`, `base-3`… when taken.
pub(crate) fn unique(base: &str, taken: &HashSet<String>) -> String {
    (1..)
        .map(|n| if n == 1 { base.to_string() } else { format!("{base}-{n}") })
        .find(|f| !taken.contains(f))
        .expect("a free name")
}

pub(crate) fn read_small(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_FILE_BYTES {
        return Err("too large to be a macro or a query".into());
    }
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

/// Writes what [`read_small`] reads again. `what`: a macro or a query, in words.
pub(crate) fn write_small(path: &Path, text: &str, what: &str) -> Result<(), String> {
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(format!("the {what} is too long, 256 KB at most: keep its text in a file of its own"));
    }
    crate::settings::write_private(path, text)
}

pub(crate) fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}
