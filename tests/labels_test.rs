//! Labels of files: the store, and files that move.

use std::path::{Path, PathBuf};

use oculus::labels::{FileLabels, Labels};
use oculus::{config::IndexConfig, db, indexer};
use tempfile::TempDir;

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    labels: Labels,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = TempDir::new().unwrap();
        let root = dir.path().canonicalize().unwrap();
        Fixture { _dir: dir, root, labels: Labels::in_memory().unwrap() }
    }

    fn path(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().into_owned()
    }

    fn write(&self, name: &str, text: &str) -> String {
        let p = self.root.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        self.path(name)
    }

    fn mv(&self, from: &str, to: &str) {
        std::fs::create_dir_all(self.root.join(to).parent().unwrap()).unwrap();
        std::fs::rename(self.root.join(from), self.root.join(to)).unwrap();
    }

    fn label(&mut self, name: &str) -> i64 {
        self.labels.create(name, "#336699", "light").unwrap()
    }

    fn give(&mut self, name: &str, label: i64) {
        let p = self.path(name);
        self.labels.assign(&[p], label, true).unwrap();
    }

    /// What each labelled file has, by its path below the folder.
    fn now(&self) -> Vec<(String, Vec<i64>)> {
        let below = |p: &str| Path::new(p).strip_prefix(&self.root).unwrap().to_string_lossy().into_owned();
        self.labels.files().unwrap().into_iter().map(|f| (below(&f.path), f.labels)).collect()
    }
}

fn has(name: &str, labels: &[i64]) -> (String, Vec<i64>) {
    (name.to_string(), labels.to_vec())
}

#[test]
fn a_label_is_made_changed_put_in_order_and_deleted() {
    let mut f = Fixture::new();
    let (a, b) = (f.label("  Run   book "), f.label("Été"));
    let names = |f: &Fixture| f.labels.labels().unwrap().into_iter().map(|l| l.name).collect::<Vec<_>>();
    assert_eq!(names(&f), ["Run book", "Été"]);

    // Taken whatever its case, accents too; its own name in another case is free.
    assert!(f.labels.create("run BOOK", "#000000", "off").unwrap_err().to_string().contains("already a label"));
    assert!(f.labels.create("été", "#000000", "off").is_err());
    f.labels.update(a, Some("RUN BOOK"), None, None).unwrap();
    assert!(f.labels.update(a, Some("ÉTÉ"), None, None).is_err());

    f.labels.update(a, None, Some("#AABBCC"), Some("strong")).unwrap();
    let l = f.labels.labels().unwrap().remove(0);
    assert_eq!((l.name.as_str(), l.colour.as_str(), l.tint.as_str()), ("RUN BOOK", "#aabbcc", "strong"));

    for (name, colour, tint) in [("", "#000000", "off"), ("a\"b", "#000000", "off"), ("x", "red", "off"), ("x", "#00000g", "off"), ("x", "#000000", "0.5")] {
        assert!(f.labels.create(name, colour, tint).is_err(), "{name} {colour} {tint}");
    }
    assert!(f.labels.create(&"x".repeat(61), "#000000", "off").is_err());

    f.write("one.md", "1");
    f.write("two.md", "2");
    f.give("one.md", a);
    f.give("one.md", b);
    f.give("two.md", a);
    assert_eq!(f.now(), [has("one.md", &[a, b]), has("two.md", &[a])]);

    // The order of the labels is the order on a file; a label not named goes below.
    let changed = f.labels.order(&[b]).unwrap();
    assert_eq!(changed, [FileLabels { path: f.path("one.md"), labels: vec![b, a] }]);
    assert_eq!(names(&f), ["Été", "RUN BOOK"]);

    let changed = f.labels.delete(a).unwrap();
    assert_eq!(changed.iter().map(|c| c.labels.clone()).collect::<Vec<_>>(), [vec![b], vec![]]);
    assert_eq!(f.now(), [has("one.md", &[b])]);
    assert!(f.labels.assign(&[f.path("two.md")], a, true).is_err(), "a deleted label is given to nothing");
    // A new label never has a deleted one's id.
    assert!(f.label("New") > b);
}

#[test]
fn labels_follow_what_is_done_in_kairo() {
    let mut f = Fixture::new();
    let (a, b) = (f.label("a"), f.label("b"));
    for n in ["d/one.md", "d/e/two.md", "d-other/three.md"] {
        f.write(n, n);
        f.give(n, a);
    }
    // A folder takes its files along, and not those of a folder whose name starts the same.
    f.mv("d", "moved");
    let changed = f.labels.renamed(&f.path("d"), &f.path("moved")).unwrap();
    assert_eq!(changed.len(), 4, "the old and the new paths");
    assert_eq!(f.now(), [has("d-other/three.md", &[a]), has("moved/e/two.md", &[a]), has("moved/one.md", &[a])]);
    // The worker may have been first: nothing more to do.
    assert!(f.labels.renamed(&f.path("d"), &f.path("moved")).unwrap().is_empty());

    f.give("moved/one.md", b);
    std::fs::copy(f.root.join("moved/one.md"), f.root.join("copy.md")).unwrap();
    f.labels.copied(&f.path("moved/one.md"), &f.path("copy.md")).unwrap();
    assert_eq!(f.now()[0], has("copy.md", &[a, b]));

    let gone = f.labels.deleted(&f.path("moved")).unwrap();
    assert!(gone.iter().all(|g| g.labels.is_empty()));
    assert_eq!(f.now(), [has("copy.md", &[a, b]), has("d-other/three.md", &[a])]);

    // Taking the last label leaves nothing behind.
    f.labels.assign(&[f.path("copy.md")], a, false).unwrap();
    f.labels.assign(&[f.path("copy.md")], b, false).unwrap();
    assert_eq!(f.now(), [has("d-other/three.md", &[a])]);
}

#[test]
fn a_file_renamed_or_moved_outside_keeps_its_labels() {
    let mut f = Fixture::new();
    let a = f.label("a");
    f.write("one.md", "one");
    f.give("one.md", a);

    f.mv("one.md", "sub/uno.md");
    let to = f.path("sub/uno.md");
    let changed = f.labels.settle_paths(&[to.clone()]).unwrap();
    assert_eq!(changed, [FileLabels { path: f.path("one.md"), labels: vec![] }, FileLabels { path: to, labels: vec![a] }]);

    // Edited meanwhile: the index says so, and it still follows afterwards.
    f.write("sub/uno.md", "longer than before");
    assert!(f.labels.settle_paths(&[f.path("sub/uno.md")]).unwrap().is_empty());
    f.mv("sub/uno.md", "one.md");
    f.labels.settle_paths(&[f.path("one.md")]).unwrap();
    assert_eq!(f.now(), [has("one.md", &[a])]);
}

#[test]
fn an_editor_that_saves_with_a_new_file_keeps_the_labels() {
    let mut f = Fixture::new();
    let a = f.label("a");
    f.write("one.md", "one");
    f.give("one.md", a);
    f.write("one.md.tmp", "saved anew");
    f.mv("one.md.tmp", "one.md");
    assert!(f.labels.settle_paths(&[f.path("one.md")]).unwrap().is_empty());
    // It is known by its new inode now.
    f.mv("one.md", "two.md");
    f.labels.settle_paths(&[f.path("two.md")]).unwrap();
    assert_eq!(f.now(), [has("two.md", &[a])]);
}

#[test]
fn nothing_is_guessed() {
    let mut f = Fixture::new();
    let a = f.label("a");
    f.write("one.md", "one");
    f.give("one.md", a);

    // A second name for a file that is still there, and an equal file of another inode.
    std::fs::hard_link(f.root.join("one.md"), f.root.join("link.md")).unwrap();
    f.write("equal.md", "one");
    assert!(f.labels.settle_paths(&[f.path("link.md"), f.path("equal.md")]).unwrap().is_empty());

    // Two new names of the same file, the old one gone.
    std::fs::hard_link(f.root.join("one.md"), f.root.join("link2.md")).unwrap();
    std::fs::remove_file(f.root.join("one.md")).unwrap();
    assert!(f.labels.settle_paths(&[f.path("link.md"), f.path("link2.md")]).unwrap().is_empty());
    assert_eq!(f.now(), [has("one.md", &[a])]);

    // They wait: a file that comes back has them.
    assert_eq!(f.labels.missing().unwrap().len(), 1);
    f.write("one.md", "back again");
    f.labels.settle_paths(&[f.path("one.md")]).unwrap();
    assert!(f.labels.missing().unwrap().is_empty());
    assert_eq!(f.now(), [has("one.md", &[a])]);
}

#[test]
fn a_log_that_rotates_keeps_its_labels_at_its_path() {
    let mut f = Fixture::new();
    let a = f.label("a");
    f.write("app.log", "old lines");
    f.give("app.log", a);
    f.mv("app.log", "app.log.1");
    f.write("app.log", "new");
    f.labels.settle_paths(&[f.path("app.log.1"), f.path("app.log")]).unwrap();
    assert_eq!(f.now(), [has("app.log", &[a])]);
}

#[test]
fn a_file_moved_while_kairo_was_closed_is_found_by_the_scan() {
    let mut f = Fixture::new();
    let a = f.label("a");
    for n in ["notes/one.md", "notes/two.md"] {
        f.write(n, "same size");
        f.give(n, a);
    }
    let mut conn = db::open(&f.root.join("index.db")).unwrap();
    let notes = f.root.join("notes");
    indexer::index_folder(&mut conn, &notes, &IndexConfig::default()).unwrap();
    assert!(f.labels.settle_all(&conn).unwrap().is_empty());

    f.mv("notes/one.md", "notes/deep/uno.md");
    std::fs::remove_file(f.root.join("notes/two.md")).unwrap();
    f.write("notes/other.md", "same size");
    indexer::reindex(&mut conn, &IndexConfig::default()).unwrap();
    f.labels.settle_all(&conn).unwrap();
    // The deleted one waits, even when `other.md` was given its inode at once (ext4 does so).
    assert_eq!(f.now(), [has("notes/deep/uno.md", &[a]), has("notes/two.md", &[a])]);
}

#[test]
fn a_missing_file_is_pointed_at_by_hand() {
    let mut f = Fixture::new();
    let (a, b) = (f.label("a"), f.label("b"));
    f.write("one.md", "one");
    f.give("one.md", a);
    std::fs::remove_file(f.root.join("one.md")).unwrap();
    f.write("new.md", "written again");
    f.give("new.md", b);
    f.labels.found(&f.path("one.md"), &f.path("new.md")).unwrap();
    assert_eq!(f.now(), [has("new.md", &[a, b])]);
    assert!(f.labels.found(&f.path("one.md"), &f.path("new.md")).is_err());
}

#[test]
fn kept_on_disk_with_a_copy_a_day() {
    let dir = TempDir::new().unwrap();
    let (file, copies) = (dir.path().join("labels.db"), dir.path().join("backups"));
    std::fs::create_dir_all(&copies).unwrap();
    for d in 1..=9 {
        std::fs::write(copies.join(format!("labels-2020-01-{d:02}.db")), "").unwrap();
    }
    std::fs::write(copies.join("other.db"), "").unwrap();
    {
        let mut l = Labels::open(&file, &copies).unwrap();
        l.create("a", "#000000", "off").unwrap();
        l.create("b", "#000000", "off").unwrap();
    }
    let mut names: Vec<String> = std::fs::read_dir(&copies).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names.len(), 8, "seven copies and the other file: {names:?}");
    // As it was before the day's first change.
    let copy = Labels::open(&copies.join(&names[6]), &copies).unwrap();
    assert!(copy.labels().unwrap().is_empty());
    // Two windows, or two starts: what one wrote the other has.
    assert_eq!(Labels::open(&file, &copies).unwrap().labels().unwrap().len(), 2);
}

#[test]
fn the_files_of_labels_by_name() {
    let mut f = Fixture::new();
    let (a, b) = (f.label("Run book"), f.label("b"));
    f.write("one.md", "1");
    f.write("two.md", "2");
    f.give("one.md", a);
    f.give("one.md", b);
    f.give("two.md", a);
    let with = |names: &[&str]| f.labels.files_with(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>()).map(|s| s.len());
    assert_eq!(with(&["run BOOK"]).unwrap(), 2);
    assert_eq!(with(&["run book", "B", "b"]).unwrap(), 1);
    assert!(with(&["b", "c"]).unwrap_err().to_string().contains("no label"));
}
