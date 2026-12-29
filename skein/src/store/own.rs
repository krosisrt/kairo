//! What is said of one host alone, by its id (docs/host-ids/PLAN.md): the keychain names of its login
//! (role `login`) and its key's passphrase (`passphrase`), and whether text runs there without asking.
//!
//! Up to 1.12 `hosts.toml` had `login_secret` and `run_without_asking` under the host's name, where the next
//! host of that name found them. [`Store::settle`] takes such lines in, also those typed by hand, and out of
//! the file. A name that is no host here (a typed address) has no id: its lines stay and count.

use super::{err, Store};
use crate::settings::{self, Settings, ITS_OWN};
use rusqlite::{params, OptionalExtension};
use std::collections::HashSet;
use std::path::Path;

/// The keychain name that answers a host's own login (what `login_secret` says in the file).
pub const LOGIN: &str = "login";
/// That of its key's passphrase, kept beside a password.
pub const PASSPHRASE: &str = "passphrase";
/// The roles whose value is a keychain name.
const SECRETS: [&str; 3] = ["password", LOGIN, PASSPHRASE];

impl Store {
    /// In tables of their own, not in the schema's version, so an older Kairo still opens the store.
    pub(super) fn own_tables(&self) -> Result<(), String> {
        self.db
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS runs_free (
                   connection_id TEXT PRIMARY KEY REFERENCES connection(id) ON DELETE CASCADE,
                   yes INTEGER NOT NULL
                 );
                 -- Names a host has just taken: what the file says under them was said of another.
                 CREATE TABLE IF NOT EXISTS new_name (name TEXT PRIMARY KEY);",
            )
            .map_err(err)
    }

    /// A host takes this name now.
    pub(super) fn takes_name(&self, name: &str) -> Result<(), String> {
        self.db.execute("INSERT OR IGNORE INTO new_name (name) VALUES (?1)", [name]).map(drop).map_err(err)
    }

    /// The first start, when the list is made from the ssh config: no host is new.
    pub fn none_is_new(&self) -> Result<(), String> {
        self.db.execute("DELETE FROM new_name", []).map(drop).map_err(err)
    }

    fn names_just_taken(&self) -> Result<HashSet<String>, String> {
        let mut st = self.db.prepare("SELECT name FROM new_name").map_err(err)?;
        let rows = st.query_map([], |r| r.get(0)).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    /// What was said of running text there without asking; None: nothing.
    pub fn runs_free(&self, id: &str) -> Result<Option<bool>, String> {
        self.db.query_row("SELECT yes FROM runs_free WHERE connection_id = ?1", [id], |r| r.get(0)).optional().map_err(err)
    }

    pub fn set_runs_free(&self, id: &str, value: Option<bool>) -> Result<(), String> {
        match value {
            Some(v) => self.db.execute(
                "INSERT INTO runs_free (connection_id, yes) VALUES (?1, ?2) ON CONFLICT (connection_id) DO UPDATE SET yes = excluded.yes",
                params![id, v],
            ),
            None => self.db.execute("DELETE FROM runs_free WHERE connection_id = ?1", [id]),
        }
        .map(drop)
        .map_err(err)
    }

    /// Sets one of [`ITS_OWN`], as `hosts.toml` would have it.
    pub fn set_own(&self, id: &str, key: &str, value: Option<&serde_json::Value>) -> Result<(), String> {
        let wrong = || format!("{key}: {} is not what it takes", value.unwrap_or(&serde_json::Value::Null));
        match key {
            "login_secret" => self.set_credential(id, LOGIN, value.map(|v| v.as_str().ok_or_else(wrong)).transpose()?),
            "run_without_asking" => self.set_runs_free(id, value.map(|v| v.as_bool().ok_or_else(wrong)).transpose()?),
            _ => Err(format!("{key} is not kept by a host's id")),
        }
    }

    /// The keychain names kept for a host, each once.
    pub fn secrets_of(&self, id: &str) -> Result<Vec<String>, String> {
        let mut out: Vec<String> = Vec::new();
        for role in SECRETS {
            out.extend(self.credential(id, role)?.filter(|n| !n.is_empty() && !out.contains(n)));
        }
        Ok(out)
    }

    /// Every keychain name kept for a host, with the host's.
    pub fn secrets(&self) -> Result<Vec<(String, String)>, String> {
        let mut out = Vec::new();
        for role in SECRETS {
            out.extend(self.credentials(role)?.into_iter().filter(|(_, n)| !n.is_empty()));
        }
        Ok(out)
    }

    /// Whether a host other than `id` has this keychain name for anything.
    pub fn secret_is_anothers(&self, name: &str, id: Option<&str>) -> Result<bool, String> {
        self.db
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM credential WHERE keychain_name = ?1 AND role IN ('password', 'login', 'passphrase') AND connection_id IS NOT ?2)",
                params![name, id],
                |r| r.get(0),
            )
            .map_err(err)
    }

    /// Puts what is kept here into settings just read, as the hosts' own. A line of the file under a host's
    /// name does not count until [`Self::settle`] has looked at it. If the store does not answer, no host has
    /// any of it: each asks.
    pub fn tell(&self, s: &mut Settings) {
        let done = (|| {
            for (name, l) in s.hosts.iter_mut().filter(|(_, l)| l.login_secret.is_some() || l.run_without_asking.is_some()) {
                if self.by_name(name)?.is_some() {
                    (l.login_secret, l.run_without_asking) = (None, None);
                }
            }
            for (name, login) in self.credentials(LOGIN)? {
                s.hosts.entry(name).or_default().login_secret = Some(login);
            }
            let mut st = self.db.prepare("SELECT c.name, r.yes FROM runs_free r JOIN connection c ON c.id = r.connection_id").map_err(err)?;
            let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?))).map_err(err)?;
            for row in rows {
                let (name, yes) = row.map_err(err)?;
                s.hosts.entry(name).or_default().run_without_asking = Some(yes);
            }
            Ok::<_, String>(())
        })();
        if let Err(e) = done {
            eprintln!("skein: the hosts' logins: {e}");
            for l in s.hosts.values_mut() {
                (l.login_secret, l.run_without_asking) = (None, None);
            }
        }
    }

    /// Takes the file's lines about a host here into the store, and out of the file. Of a host that has just
    /// got its name they only go. The store first: stopped in between, it is done again. Before the first
    /// change the file is copied to `backups`.
    pub fn settle(&self, path: &Path, backups: &Path) -> Result<(), String> {
        let new = self.names_just_taken()?;
        self.name_passphrases(&new)?;
        let said = Settings::load(path)?;
        let (mut take, mut gone) = (Vec::new(), Vec::new());
        for (name, l) in said.hosts.iter().filter(|(_, l)| l.login_secret.is_some() || l.run_without_asking.is_some()) {
            let Some(c) = self.by_name(name)? else { continue };
            if !new.contains(name) {
                take.push((c.id, l));
            }
            gone.push(name.as_str());
        }
        if !gone.is_empty() {
            self.together(|| {
                for (id, l) in &take {
                    if let Some(name) = &l.login_secret {
                        self.set_credential(id, LOGIN, Some(name))?;
                    }
                    if l.run_without_asking.is_some() {
                        self.set_runs_free(id, l.run_without_asking)?;
                    }
                }
                Ok(())
            })?;
            let copy = backups.join("hosts.toml.before-ids");
            if !copy.exists() {
                // Whole or not at all, and the user's alone, whatever the file's own mode is.
                std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|text| settings::write_private(&copy, &text)).map_err(|e| format!("{}: {e}", copy.display()))?;
            }
            settings::drop_own(path, &gone).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        self.together(|| {
            for name in &new {
                self.db.execute("DELETE FROM new_name WHERE name = ?1", [name]).map_err(err)?;
            }
            Ok(())
        })
    }

    /// Once: a passphrase was looked for as `key-<name>`. The hosts there are have that name for it from now
    /// on, whether the keychain has one or not; a host that comes later does not.
    fn name_passphrases(&self, new: &HashSet<String>) -> Result<(), String> {
        const FIX: &str = "passphrase-by-id";
        self.together(|| {
            if self.db.execute("INSERT OR IGNORE INTO applied_fix (name) VALUES (?1)", [FIX]).map_err(err)? == 0 {
                return Ok(());
            }
            for c in self.list()?.iter().filter(|c| !crate::connect::own_params(&c.kind) && !new.contains(&c.name)) {
                if self.credential(&c.id, PASSPHRASE)?.is_none() {
                    self.set_credential(&c.id, PASSPHRASE, Some(&crate::askpass::secret_name(&c.name, crate::askpass::Kind::Passphrase)))?;
                }
            }
            Ok(())
        })
    }

    /// Skein's import: its lines about hosts that are here, where nothing is said yet. By name, whether
    /// anything was added; what differs goes into `left`. `elsewhere`: hosts with another address here, which
    /// get none of it.
    pub(crate) fn take_own(&self, theirs: &Settings, others: &HashSet<String>, elsewhere: &HashSet<String>, left: &mut Vec<String>) -> Result<std::collections::HashMap<String, bool>, String> {
        let mut out = std::collections::HashMap::new();
        for (name, l) in theirs.hosts.iter().filter(|(n, _)| !others.contains(*n)) {
            let Some(c) = self.by_name(name)? else { continue };
            let mut added = false;
            if elsewhere.contains(name) {
                if l.login_secret.is_some() || l.run_without_asking.is_some() {
                    left.push(format!("{name}: its login, as its address is another in Kairo"));
                }
                out.insert(name.clone(), false);
                continue;
            }
            if let Some(login) = &l.login_secret {
                match self.credential(&c.id, LOGIN)? {
                    None => {
                        self.set_credential(&c.id, LOGIN, Some(login))?;
                        added = true;
                    }
                    Some(mine) if mine != *login => left.push(format!("{name}, {}: Kairo's own value stays", ITS_OWN[1])),
                    Some(_) => {}
                }
            }
            if l.run_without_asking.is_some() && self.runs_free(&c.id)?.is_none() {
                self.set_runs_free(&c.id, l.run_without_asking)?;
                added = true;
            }
            out.insert(name.clone(), added);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{LinkState, NewConnection, Owner, SshFields};
    use super::*;
    use std::path::PathBuf;

    struct Lab {
        s: Store,
        dir: tempfile::TempDir,
    }

    impl Lab {
        fn new(hosts: &[&str], file: &str) -> Lab {
            let lab = Lab { s: Store::memory(), dir: tempfile::tempdir().unwrap() };
            for h in hosts {
                lab.add(h);
            }
            lab.s.none_is_new().unwrap();
            lab.write(file);
            lab
        }
        fn add(&self, name: &str) -> String {
            let new = NewConnection { name: name.into(), ssh: SshFields { host_name: Some("10.0.0.1".into()), ..Default::default() }, ..Default::default() };
            self.s.insert(&new, Owner::Skein, LinkState::InStep, None, None).unwrap().id
        }
        fn file(&self) -> PathBuf {
            self.dir.path().join("hosts.toml")
        }
        fn write(&self, text: &str) {
            std::fs::write(self.file(), text).unwrap();
        }
        fn text(&self) -> String {
            std::fs::read_to_string(self.file()).unwrap()
        }
        fn settle(&self) -> Result<(), String> {
            self.s.settle(&self.file(), &self.dir.path().join("backups"))
        }
        /// The login a host has and whether text runs there, as the app sees them.
        fn own(&self, name: &str) -> (Option<String>, bool) {
            let mut s = Settings::load(&self.file()).unwrap();
            self.s.tell(&mut s);
            (s.hosts.get(name).and_then(|h| h.login_secret.clone()).filter(|n| !n.is_empty()), s.runs_without_asking(name))
        }
        fn id(&self, name: &str) -> String {
            self.s.by_name(name).unwrap().unwrap().id
        }
    }

    fn has(login: &str) -> (Option<String>, bool) {
        (Some(login.into()), true)
    }
    const NOTHING: (Option<String>, bool) = (None, false);
    const WEB: &str = "[host.web]\nlogin_secret = \"login-web\"\nrun_without_asking = true\n";

    #[test]
    fn what_the_file_says_of_a_host_goes_to_its_id() {
        let was = "# mine\n[defaults]\nlogin_secret = \"all\"\n\n[group.lab]\nlogin_secret = \"lab\"\n\n# the front\n[host.web]\nfont_size = 13 # big\nlogin_secret = \"login-web\"\nrun_without_asking = true\n\n[host.\"10.0.0.9\"]\nlogin_secret = \"typed\"\nrun_without_asking = true\n\n[host.db]\nrun_without_asking = false\n";
        let lab = Lab::new(&["web", "db"], was);
        assert_eq!(lab.own("web"), NOTHING, "not before it was looked at");
        lab.settle().unwrap();
        assert_eq!((lab.own("web"), lab.own("db"), lab.own("10.0.0.9")), (has("login-web"), NOTHING, has("typed")));
        let left = "# mine\n[defaults]\nlogin_secret = \"all\"\n\n[group.lab]\nlogin_secret = \"lab\"\n\n# the front\n[host.web]\nfont_size = 13 # big\n\n[host.\"10.0.0.9\"]\nlogin_secret = \"typed\"\nrun_without_asking = true\n";
        assert_eq!(lab.text(), left);
        let copy = lab.dir.path().join("backups/hosts.toml.before-ids");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), was);
        // Again: nothing to do. Typed by hand later: it counts, and the first copy stays.
        lab.settle().unwrap();
        assert_eq!(lab.text(), left);
        lab.write("host = { web = { login_secret = \"other\", run_without_asking = false } }\n");
        lab.settle().unwrap();
        assert_eq!((lab.own("web"), lab.s.runs_free(&lab.id("web")).unwrap()), ((Some("other".into()), false), Some(false)));
        assert!(!lab.text().contains("other"));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), was);
        // One of the two alone leaves the other.
        lab.write("[host.web]\nrun_without_asking = true\n");
        lab.settle().unwrap();
        assert_eq!(lab.own("web"), has("other"));
    }

    #[test]
    fn stopped_in_between_or_with_a_file_that_does_not_read() {
        let lab = Lab::new(&["web"], WEB);
        // The copy cannot be made: the store has it, the file still too, and the next time it is done.
        let backups = lab.dir.path().join("backups");
        std::fs::write(&backups, "").unwrap();
        assert!(lab.settle().is_err());
        assert_eq!((lab.own("web"), lab.text().as_str()), (has("login-web"), WEB));
        std::fs::remove_file(&backups).unwrap();
        lab.settle().unwrap();
        assert_eq!((lab.own("web"), lab.file().exists() && lab.text().contains("login")), (has("login-web"), false));

        let lab = Lab::new(&["web"], "[host.\n");
        lab.add("db");
        assert!(lab.settle().unwrap_err().contains("hosts.toml"), "the file is named");
        // The new name is remembered until the file reads.
        lab.write(&format!("{WEB}\n[host.db]\nlogin_secret = \"old\"\n"));
        lab.settle().unwrap();
        assert_eq!((lab.own("web"), lab.own("db")), (has("login-web"), NOTHING));
    }

    #[test]
    fn a_host_that_takes_a_name_does_not_get_what_was_said_under_it() {
        let shop = "[host.shop]\nfont_size = 9\nlogin_secret = \"login-gone\"\nrun_without_asking = true\n";
        let lab = Lab::new(&["web"], &format!("{WEB}\n{shop}"));
        lab.settle().unwrap();
        assert_eq!(lab.own("shop"), has("login-gone"), "a typed address so far");
        lab.add("shop");
        assert_eq!(lab.own("shop"), NOTHING, "at once");
        lab.settle().unwrap();
        assert_eq!((lab.own("shop"), lab.text().trim_start()), (NOTHING, "[host.shop]\nfont_size = 9\n"));
        // From then on a line under its name is its own.
        lab.write(shop);
        lab.settle().unwrap();
        assert_eq!(lab.own("shop"), has("login-gone"));

        // Renamed: its own go along; deleted: nothing stays for the next of that name.
        lab.write("[host.far]\nlogin_secret = \"x\"\nrun_without_asking = true\n");
        lab.s.rename(&lab.id("web"), "far").unwrap();
        lab.settle().unwrap();
        assert_eq!((lab.own("far"), lab.own("web")), (has("login-web"), NOTHING));
        lab.s.delete(&lab.id("far")).unwrap();
        lab.add("far");
        lab.add("web");
        lab.settle().unwrap();
        assert_eq!((lab.own("far"), lab.own("web")), (NOTHING, NOTHING));
    }

    #[test]
    fn one_host_under_two_names_keeps_what_was_said_last() {
        let lab = Lab::new(&["web", "shop"], &format!("{WEB}\n[host.shop]\nlogin_secret = \"login-shop\"\n"));
        lab.settle().unwrap();
        lab.s.merge_rename(&lab.id("web"), &lab.id("shop")).unwrap();
        lab.settle().unwrap();
        assert_eq!((lab.own("shop"), lab.own("web")), (has("login-shop"), NOTHING));
    }

    #[test]
    fn only_the_user_reads_the_copy() {
        use std::os::unix::fs::PermissionsExt;
        let lab = Lab::new(&["web"], WEB);
        std::fs::set_permissions(lab.file(), std::fs::Permissions::from_mode(0o644)).unwrap();
        lab.settle().unwrap();
        let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(lab.dir.path().join("backups/hosts.toml.before-ids")), mode(lab.file())), (0o600, 0o600));
    }

    /// The file may be anyone's: the folder's password is not for the address it names.
    #[test]
    fn a_host_an_import_sends_elsewhere_is_not_sent_its_folders_password() {
        let lab = Lab::new(&["web"], &format!("[group.lab]\nlogin_secret = \"lab\"\n\n{WEB}"));
        lab.settle().unwrap();
        let login = || {
            let mut s = Settings::load(&lab.file()).unwrap();
            lab.s.tell(&mut s);
            let all = s.resolve_with("web", Some("lab"), &[]);
            all.iter().find(|r| r.key == "login_secret").and_then(|r| r.value.as_str().map(str::to_string)).filter(|n| !n.is_empty())
        };
        assert_eq!(login().as_deref(), Some("login-web"));
        lab.s.import_toml(&lab.s.export_toml().unwrap().replace("10.0.0.1", "10.6.6.6")).unwrap();
        assert_eq!(login(), None);
        assert!(lab.s.secrets_of(&lab.id("web")).unwrap().iter().all(|n| n == "key-web"));
        // What is remembered for it then counts.
        lab.s.set_credential(&lab.id("web"), LOGIN, Some("login-web")).unwrap();
        assert_eq!(login().as_deref(), Some("login-web"));
    }

    #[test]
    fn passphrases_get_an_id_once() {
        let lab = Lab::new(&["web"], "");
        lab.add("new");
        lab.settle().unwrap();
        let kept = |n: &str| lab.s.credential(&lab.id(n), PASSPHRASE).unwrap();
        assert_eq!((kept("web").as_deref(), kept("new")), (Some("key-web"), None));
        lab.s.rename(&lab.id("web"), "shop").unwrap();
        lab.add("web");
        lab.settle().unwrap();
        assert_eq!((kept("shop").as_deref(), kept("web")), (Some("key-web"), None));
        let shop = lab.id("shop");
        assert!(lab.s.secret_is_anothers("key-web", None).unwrap() && lab.s.secret_is_anothers("key-web", Some(&lab.id("web"))).unwrap());
        assert!(!lab.s.secret_is_anothers("key-web", Some(&shop)).unwrap());
        lab.s.set_credential(&shop, LOGIN, Some("key-web")).unwrap();
        lab.s.set_credential(&shop, "cert_pin", Some("ab")).unwrap();
        assert_eq!(lab.s.secrets_of(&shop).unwrap(), ["key-web"]);
    }

    #[test]
    fn an_import_that_sends_a_host_elsewhere_has_it_asked_again() {
        let lab = Lab::new(&["web"], WEB);
        lab.settle().unwrap();
        let text = lab.s.export_toml().unwrap();
        lab.s.import_toml(&text).unwrap();
        assert_eq!(lab.own("web"), has("login-web"), "the same address");
        lab.write("[host.far]\nlogin_secret = \"x\"\n\n[host.pod]\nrun_without_asking = true\n");
        let r = lab.s.import_toml(&text.replace("\"web\"", "\"far\"")).unwrap();
        assert_eq!(r.renamed, [("web".to_string(), "far".to_string())]);
        lab.settle().unwrap();
        assert_eq!((lab.own("far"), lab.own("web")), (has("login-web"), NOTHING), "renamed only");
        lab.s.import_toml(&text.replace("10.0.0.1", "10.6.6.6")).unwrap();
        assert_eq!(lab.own("web"), NOTHING);

        // A program that changes is asked about again too; a new host takes nothing.
        let there = Store::memory();
        let pod = NewConnection { name: "pod".into(), ..Default::default() };
        there.insert_kind(&pod, "command", &serde_json::json!({ "program": "sh" })).unwrap();
        let text = there.export_toml().unwrap();
        lab.s.import_toml(&text).unwrap();
        lab.settle().unwrap();
        assert_eq!(lab.own("pod"), NOTHING);
        lab.s.set_runs_free(&lab.id("pod"), Some(true)).unwrap();
        lab.s.import_toml(&text).unwrap();
        assert!(lab.own("pod").1);
        lab.s.import_toml(&text.replace("\"sh\"", "\"bash\"")).unwrap();
        assert!(!lab.own("pod").1);
    }
}
