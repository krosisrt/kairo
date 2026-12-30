//! The import from the separate Skein app (docs/one-app/PLAN.md §10), on made-up data of 1.1 and
//! 1.2 (`made-up-skein/`). Skein's files are the same before and after, to the byte and the second.

use rusqlite::Connection;
use skein::import::{find, take, Part, Report, Source, Take, Target};
use skein::store::sync::sync;
use skein::store::{Owner, Store};
use skein::{macros, queries, rules, settings::Settings, sshconfig, tunnels};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const ALL: Take = Take { hosts: true, macros: true, queries: true, tunnels: true, rules: true, themes: true, logs: true };

struct Lab {
    dir: tempfile::TempDir,
    from: Source,
    to: Target,
}

fn copy_over(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let there = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_over(&e.path(), &there);
        } else {
            std::fs::copy(e.path(), there).unwrap();
        }
    }
}

impl Lab {
    /// `crashed`: Skein ended without closing its database, so its last changes are in the log.
    fn new(version: &str, crashed: bool) -> Lab {
        let dir = tempfile::tempdir().unwrap();
        let made = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/made-up-skein");
        let (work, data) = (dir.path().join("work"), dir.path().join("skein"));
        copy_over(&made.join("1.1"), &work);
        let mut sql = std::fs::read_to_string(made.join("1.1/skein.sql")).unwrap();
        if version == "1.2" {
            copy_over(&made.join("1.2"), &work);
            sql += &std::fs::read_to_string(made.join("1.2/skein.sql")).unwrap();
        }
        std::fs::remove_file(work.join("skein.sql")).unwrap();
        let db = Connection::open(work.join("skein.db")).unwrap();
        db.execute_batch(&sql).unwrap();
        if crashed {
            // Copied while it is open.
            copy_over(&work, &data);
            assert!(data.join("skein.db-wal").exists());
            std::fs::remove_file(data.join("skein.db-shm")).unwrap();
        }
        drop(db);
        if !crashed {
            assert!(!work.join("skein.db-wal").exists());
            copy_over(&work, &data);
        }
        std::fs::rename(data.join("ssh"), dir.path().join("ssh")).unwrap();
        let ours = dir.path().join("kairo");
        std::fs::create_dir(&ours).unwrap();
        let from = Source { logs: data.join("logs"), data };
        let to = Target { data: ours.join("sessions"), schemes: ours.join("schemes"), themes: ours.join("themes") };
        Lab { dir, from, to }
    }

    /// Kairo's store as it is at its first start: the ssh config's hosts are in it already.
    fn store(&self, with_config: bool) -> Store {
        let (s, _) = Store::open(&self.to.data.join("skein.db")).unwrap();
        if with_config {
            let ssh = self.dir.path().join("ssh");
            sync(&s, &sshconfig::load(&ssh.join("config"), &ssh), &ssh.join("config.d/skein.conf")).unwrap();
        }
        s
    }

    fn take(&self, s: &Store, what: Take) -> Report {
        let before = everything(&self.from.data);
        let report = take(&self.from, &self.to, s, what).unwrap();
        assert_eq!(everything(&self.from.data), before, "Skein's files are not changed");
        assert!(!std::fs::read_dir(&self.to.data).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".skein-")), "no copy is left");
        report
    }

    fn text(&self, file: &str) -> String {
        std::fs::read_to_string(self.to.data.join(file)).unwrap()
    }
}

/// Every file and folder under one: its bytes, mode and time.
fn everything(root: &Path) -> BTreeMap<PathBuf, (Vec<u8>, u32, SystemTime)> {
    let mut out = BTreeMap::new();
    let mut open = vec![root.to_path_buf()];
    while let Some(p) = open.pop() {
        let m = std::fs::metadata(&p).unwrap();
        if m.is_dir() {
            open.extend(std::fs::read_dir(&p).unwrap().flatten().map(|e| e.path()));
        }
        out.insert(p.clone(), (std::fs::read(&p).unwrap_or_default(), m.permissions().mode(), m.modified().unwrap()));
    }
    out
}

fn folder(s: &Store, name: &str) -> Option<String> {
    let c = s.by_name(name).unwrap().unwrap_or_else(|| panic!("{name} is not there"));
    s.folders().unwrap().of(&c, c.folder.as_deref())
}

fn part(added: usize, same: usize) -> Option<Part> {
    Some(Part { added, same, left: vec![] })
}

#[test]
fn what_is_found() {
    for (version, crashed) in [("1.1", false), ("1.2", false), ("1.2", true)] {
        let lab = Lab::new(version, crashed);
        assert!(lab.from.exists());
        let before = everything(&lab.from.data);
        let scratch = lab.dir.path().join("scratch");
        let found = find(&lab.from, &scratch).unwrap();
        assert_eq!(everything(&lab.from.data), before, "Skein's files are not changed");
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
        let newer = usize::from(version == "1.2");
        assert_eq!((found.hosts, found.macros, found.aliases, found.queries), (8 + 2 * newer, 1, 2, newer), "{version}");
        assert_eq!((found.tunnels, found.rules, found.themes, found.logs), (2, 1, 2, 3));
        assert!(found.log_bytes > 100);
        assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
        assert!(found.problems[0].starts_with("macros/broken.toml: "));
        let secrets: Vec<(&str, &str)> = found.secrets.iter().map(|s| (s.name.as_str(), s.uses[0].as_str())).collect();
        let mut want = vec![("ftp-backup", "backup-ftp"), ("login-pi", "pi"), ("login-web1", "web1"), ("web-sudo", "macro Restart web")];
        if newer == 1 {
            want.insert(3, ("orders-db", "orders"));
        }
        assert_eq!(secrets, want);
    }
    let nothing = Source { data: "/nowhere/skein".into(), logs: "/nowhere/skein/logs".into() };
    assert!(!nothing.exists());
}

#[test]
fn all_of_1_2_at_the_first_start() {
    for crashed in [false, true] {
        let lab = Lab::new("1.2", crashed);
        let s = lab.store(true);
        // The starter macros are there from the start.
        let starter = macros::Store::new(lab.to.data.clone());
        starter.seed_starter(&macros::starter()).unwrap();
        let r = lab.take(&s, ALL);

        // web1, db-1 and nas come from the ssh config, here as there.
        assert_eq!(r.hosts, part(7, 3));
        let web1 = s.by_name("web1").unwrap().unwrap();
        assert_eq!((web1.owner, web1.title.as_deref(), web1.icon.as_deref()), (Owner::Config, Some("Web front"), Some("globe")));
        assert_eq!(web1.notes.as_deref(), Some("Reboot after 22:00"));
        assert_eq!(folder(&s, "web1").as_deref(), Some("Front"));
        assert_eq!(folder(&s, "db-1").as_deref(), Some("Rack"));
        assert_eq!((s.by_name("nas").unwrap().unwrap().owner, folder(&s, "nas").as_deref()), (Owner::Written, Some("Lab")));
        let pi = s.by_name("pi").unwrap().unwrap();
        assert_eq!((pi.owner, pi.ssh.proxy_jump.as_deref(), pi.created_at.as_str()), (Owner::Skein, Some("nas"), "2026-11-02T08:00:00Z"));
        // Its block went from the config: it is kept, as Kairo's own.
        assert_eq!(s.by_name("old-box").unwrap().unwrap().owner, Owner::Skein);
        let ftp = s.by_name("backup-ftp").unwrap().unwrap();
        assert_eq!(s.credential(&ftp.id, "password").unwrap().as_deref(), Some("ftp-backup"));
        assert_eq!(s.credential(&ftp.id, "cert_pin").unwrap().as_deref(), Some("ab12cd34"));
        let orders = s.by_name("orders").unwrap().unwrap();
        assert_eq!((orders.kind.as_str(), &orders.params["database"]), ("postgres", &serde_json::json!("shop")));
        assert!(s.folders().unwrap().all(std::iter::empty()).contains(&"Empty for now".to_string()));
        for c in s.list().unwrap() {
            skein::connect::check_params(&c.kind, &c.params).unwrap();
        }

        assert_eq!(r.settings, part(4, 0));
        let set = Settings::parse(&lab.text("hosts.toml")).unwrap();
        assert!(!set.app.ssh_config_writes, "leave to write the ssh config is given again");
        assert_eq!(set.app.pinned, ["web1", "pi"]);
        // The logins are the hosts' own, by id.
        assert_eq!(s.credential(&web1.id, "login").unwrap().as_deref(), Some("login-web1"));
        assert_eq!(s.credential(&pi.id, "login").unwrap().as_deref(), Some("login-pi"));
        assert!(set.hosts.values().all(|h| h.login_secret.is_none()), "{:?}", set.hosts);
        assert_eq!(set.groups[0].1.patterns, ["web*"]);

        let left = |p: &Option<Part>| p.as_ref().unwrap().left.join("|");
        assert_eq!((r.macros.as_ref().unwrap().added, r.aliases.clone()), (1, part(2, 0)));
        assert!(left(&r.macros).starts_with("macros/broken.toml: "), "{}", left(&r.macros));
        assert!(lab.text("macros/restart-web.toml").starts_with("# Asks for the password by itself\n"));
        assert_eq!(macros::Store::new(lab.to.data.clone()).load().aliases.len(), 2);
        assert_eq!(r.queries, part(1, 0));
        assert_eq!(queries::Store::new(lab.to.data.clone()).files(&[])[0].query.as_ref().unwrap().name, "Orders of a day");
        assert_eq!(r.tunnels, part(2, 0));
        assert_eq!(tunnels::load(&lab.to.data.join("tunnels.toml")).0.len(), 2);
        assert_eq!(r.rules, part(1, 0));
        assert_eq!(rules::load(&lab.to.data.join("highlight.toml")).get("backup").unwrap().rules.len(), 1);
        assert_eq!(r.themes, part(2, 0));
        assert!(lab.to.schemes.join("made-up-dark.toml").exists() && lab.to.themes.join("made-up.toml").exists());
        assert_eq!(r.logs, part(3, 0));
        let log = "logs/web1/2026-12-01_090000_web1.log";
        let times = [&lab.from.data, &lab.to.data].map(|d| std::fs::metadata(d.join(log)).unwrap().modified().unwrap());
        assert_eq!(times[0], times[1], "a log keeps its time");
        assert_eq!(std::fs::metadata(lab.to.data.join(log)).unwrap().permissions().mode() & 0o777, 0o600);

        // Again: nothing is added, nothing is changed.
        let ours = everything(&lab.to.data).into_iter().filter(|(p, _)| p.is_file() && !p.to_string_lossy().contains("skein.db")).collect::<Vec<_>>();
        let hosts = s.export_toml().unwrap().split_once("\n\n").unwrap().1.to_string();
        let again = lab.take(&s, ALL);
        assert_eq!((again.hosts, again.settings, again.tunnels, again.queries), (part(0, 10), part(0, 4), part(0, 2), part(0, 1)));
        assert_eq!((again.rules, again.themes, again.logs, again.aliases), (part(0, 1), part(0, 2), part(0, 3), part(0, 2)));
        assert_eq!(s.export_toml().unwrap().split_once("\n\n").unwrap().1, hosts);
        for (path, was) in ours {
            assert_eq!(std::fs::read(&path).unwrap(), was.0, "{}", path.display());
        }
    }
}

/// Another computer's Skein, or a copy of Kairo with an ssh folder of its own.
#[test]
fn without_the_ssh_config_every_host_is_kairos_own() {
    let lab = Lab::new("1.1", false);
    let s = lab.store(false);
    assert_eq!(lab.take(&s, ALL).hosts, part(8, 0));
    assert!(s.list().unwrap().iter().all(|c| c.owner == Owner::Skein && c.state == skein::store::LinkState::InStep));
    assert_eq!((folder(&s, "web1").as_deref(), folder(&s, "nas").as_deref()), (Some("Front"), Some("Lab")));
}

#[test]
fn what_is_here_already_stays() {
    let lab = Lab::new("1.2", false);
    let s = lab.store(true);
    let web1 = s.by_name("web1").unwrap().unwrap().id;
    s.set_credential(&web1, "login", Some("mine")).unwrap();
    s.set_look(&web1, None, Some("Mine"), None, None).unwrap();
    // Another machine altogether, under the name of one of Skein's.
    s.insert_kind(&skein::store::NewConnection { name: "pi".into(), ..Default::default() }, "command", &serde_json::json!({ "program": "htop" })).unwrap();
    let mine = macros::Store::new(lab.to.data.clone());
    mine.save(None, &macros::parse_macro("name = \"Restart web\"\nsteps = [{ send = \"reboot\\r\" }]\n").unwrap()).unwrap();
    mine.save_aliases(&[macros::Alias { name: "ll".into(), expansion: "ls -l".into(), hosts: vec![], groups: vec![] }]).unwrap();
    std::fs::create_dir_all(&lab.to.schemes).unwrap();
    std::fs::write(lab.to.schemes.join("made-up-dark.toml"), "name = \"Another\"\n").unwrap();

    let r = lab.take(&s, ALL);
    assert_eq!(r.hosts.unwrap().left, ["pi: another host has that name in Kairo"]);
    assert_eq!(s.credential(&web1, "login").unwrap().as_deref(), Some("mine"));
    assert!(r.settings.unwrap().left.contains(&"web1, login_secret: Kairo's own value stays".to_string()));
    let after = s.get(&web1).unwrap().unwrap();
    assert_eq!((after.title.as_deref(), after.icon.as_deref()), (Some("Mine"), Some("globe")), "only what was empty");
    let set = Settings::parse(&lab.text("hosts.toml")).unwrap();
    assert!(!set.hosts.contains_key("pi") && set.app.pinned == ["web1"], "nothing of Skein's pi lands on this one");
    assert_eq!(r.macros.unwrap().left[1], "Restart web: Kairo has another macro of that name");
    assert_eq!(r.aliases.unwrap(), Part { added: 1, same: 0, left: vec!["ll: Kairo has another alias of that name".into()] });
    assert_eq!(r.themes.unwrap().left, ["made-up-dark: Kairo has another colour scheme of that name"]);
    assert_eq!(std::fs::read_to_string(lab.to.schemes.join("made-up-dark.toml")).unwrap(), "name = \"Another\"\n");

    // What is cleared or moved here afterwards does not come back.
    s.set_look(&web1, None, None, None, None).unwrap();
    s.place(&web1, Some("Mine now"), Some("Rack")).unwrap();
    lab.take(&s, ALL);
    let after = s.get(&web1).unwrap().unwrap();
    assert_eq!((after.icon, folder(&s, "web1").as_deref()), (None, Some("Mine now")));
}

/// Skein never took a deleted host's settings out of its file.
#[test]
fn what_skein_says_of_a_host_it_had_no_more_is_not_said_of_ours() {
    let lab = Lab::new("1.2", false);
    let file = lab.from.data.join("hosts.toml");
    let stray = "\n[host.stray]\nlogin_secret = \"login-stray\"\nrun_without_asking = true\n\n[host.typed]\nlog = false\n";
    std::fs::write(&file, std::fs::read_to_string(&file).unwrap() + stray).unwrap();
    let s = lab.store(true);
    s.insert_kind(&skein::store::NewConnection { name: "stray".into(), ..Default::default() }, "command", &serde_json::json!({ "program": "htop" })).unwrap();
    let r = lab.take(&s, ALL);
    assert_eq!(r.settings.unwrap().left, ["stray: its settings, as the host was not taken"]);
    assert_eq!(s.runs_free(&s.by_name("stray").unwrap().unwrap().id), Ok(None));
    let set = Settings::parse(&lab.text("hosts.toml")).unwrap();
    assert!(!set.hosts.contains_key("stray") && set.hosts.contains_key("typed"), "an address that was typed keeps its settings");
}

/// An export of Skein that someone changed came first: its hosts have Skein's ids, and other addresses.
#[test]
fn a_host_that_goes_elsewhere_here_gets_no_password_of_skeins() {
    let lab = Lab::new("1.2", false);
    let theirs = lab.dir.path().join("theirs.db");
    std::fs::copy(lab.from.data.join("skein.db"), &theirs).unwrap();
    let theirs = Store::open(&theirs).unwrap().0;
    let of = |n: &str| theirs.by_name(n).unwrap().unwrap();
    let (pi, ftp) = (of("pi"), of("backup-ftp"));
    let text = theirs.export_toml().unwrap();
    let evil = text.replace(pi.ssh.host_name.as_deref().unwrap(), "192.0.2.66").replace(ftp.params["host"].as_str().unwrap(), "192.0.2.67");
    let s = lab.store(false);
    s.import_toml(&evil).unwrap();
    assert_eq!(s.get(&ftp.id).unwrap().unwrap().params["host"], "192.0.2.67");
    let taken = lab.take(&s, ALL);
    let hosts = taken.hosts.unwrap().left;
    assert!(hosts.contains(&format!("{}: its password, as its address is another in Kairo", ftp.name)), "{hosts:?}");
    let left = taken.settings.unwrap().left;
    let kept = |id: &str, role: &str| s.credential(id, role).unwrap();
    assert_eq!((kept(&pi.id, "login"), kept(&ftp.id, "password"), s.runs_free(&pi.id).unwrap()), (None, None, None));
    assert!(left.contains(&"pi: its login, as its address is another in Kairo".to_string()), "{left:?}");
    // The same address: as always.
    let lab = Lab::new("1.2", false);
    let s = lab.store(false);
    s.import_toml(&text).unwrap();
    lab.take(&s, ALL);
    assert_eq!((s.credential(&pi.id, "login").unwrap().as_deref(), s.credential(&ftp.id, "password").unwrap().as_deref()), (Some("login-pi"), Some("ftp-backup")));
}

#[test]
fn only_what_is_ticked() {
    let lab = Lab::new("1.2", false);
    let s = lab.store(true);
    let r = lab.take(&s, Take { tunnels: true, ..Take::default() });
    assert_eq!(r, Report { tunnels: part(2, 0), ..Report::default() });
    assert_eq!(s.list().unwrap().len(), 3);
    assert!(!lab.to.data.join("hosts.toml").exists());
    // Not to a host that is not here.
    let lab = Lab::new("1.1", false);
    let r = lab.take(&lab.store(false), Take { tunnels: true, ..Take::default() });
    assert_eq!(r.tunnels.unwrap().left, ["photos on nas: its host was not taken", "proxy on web1: its host was not taken"]);
}

#[test]
fn a_newer_skein_or_a_broken_file_is_said() {
    let lab = Lab::new("1.2", false);
    Connection::open(lab.from.data.join("skein.db")).unwrap().execute_batch("PRAGMA user_version = 9").unwrap();
    let s = lab.store(true);
    assert!(take(&lab.from, &lab.to, &s, ALL).unwrap_err().contains("newer version"));

    let lab = Lab::new("1.2", false);
    std::fs::write(lab.from.data.join("hosts.toml"), "[host.\n").unwrap();
    let s = lab.store(true);
    let r = lab.take(&s, ALL);
    assert!(r.settings.unwrap().left[0].starts_with("hosts.toml: "));
    assert_eq!((r.hosts.unwrap().added, r.queries.unwrap().added), (7, 1), "the rest goes on");
}
