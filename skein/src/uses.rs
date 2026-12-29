//! What uses each password in the keychain: for Settings › Secrets, for the import from Skein, and before one
//! is deleted with its host. The keychain is not asked.

use crate::{macros, secrets, settings::Settings};
use serde::Serialize;
use std::collections::BTreeMap;

/// The name of a keychain entry, and what uses it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Secret {
    pub name: String,
    pub uses: Vec<String>,
}

/// The names in use, in order. `hosts`: those the store has, each host's name with the entry's.
pub fn secrets(hosts: Vec<(String, String)>, s: &Settings, macros: Option<&macros::Store>) -> Vec<Secret> {
    let mut all: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut add = |name: &str, used: String| {
        if macros::is_secret_name(name) {
            let uses = all.entry(name.to_string()).or_default();
            if !uses.contains(&used) {
                uses.push(used);
            }
        }
    };
    for (host, name) in hosts {
        add(&name, host);
    }
    let layers = std::iter::once(("every host".to_string(), &s.defaults))
        .chain(s.groups.iter().map(|(n, g)| (format!("folder {n}"), &g.layer)))
        .chain(s.hosts.iter().map(|(n, l)| (n.clone(), l)));
    for (who, layer) in layers {
        if let Some(name) = &layer.login_secret {
            add(name, who.clone());
        }
        for name in layer.startup.iter().flatten().flat_map(|t| named_in(t)) {
            add(name, who.clone());
        }
    }
    if let Some(macros) = macros {
        for f in macros.files() {
            let text = macros.folder().text(&f.file).unwrap_or_default();
            for name in named_in(&text) {
                add(name, format!("macro {}", f.item.as_ref().map_or(f.file.as_str(), |m| m.name.as_str())));
            }
        }
        let aliases = macros.load().aliases;
        for a in &aliases {
            for name in named_in(&a.expansion) {
                add(name, format!("alias {}", a.name));
            }
        }
        // One that does not read still uses what it names.
        let text = std::fs::read_to_string(macros.aliases_path()).unwrap_or_default();
        for name in named_in(&text).filter(|n| !aliases.iter().any(|a| named_in(&a.expansion).any(|m| m == *n))) {
            add(name, "aliases.toml".into());
        }
    }
    all.into_iter().map(|(name, uses)| Secret { name, uses }).collect()
}

/// Deletes a removed host's passwords, but for those something else uses. `used` is asked just before each is
/// deleted, with [`secrets::naming`] held: a keychain can wait for the user, and meanwhile another host may be
/// given the name. Returns what had to stay, with why.
pub fn forget(keychain: &dyn secrets::Store, names: impl IntoIterator<Item = String>, used: impl Fn() -> Result<Vec<Secret>, String>) -> Vec<String> {
    let mut left = Vec::new();
    for name in names {
        let _naming = secrets::naming();
        let done = match used() {
            Ok(used) if used.iter().any(|u| u.name == name) => continue,
            Ok(_) => keychain.delete(&name),
            Err(e) => Err(format!("it is not known whether something else uses it: {e}")),
        };
        if let Err(e) = done {
            left.push(format!("{name}: {e}"));
        }
    }
    left
}

/// Each `{{secret:name}}` in a text.
fn named_in(text: &str) -> impl Iterator<Item = &str> {
    text.split("{{secret:").skip(1).filter_map(|t| t.split_once("}}").map(|(name, _)| name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_uses_a_secret() {
        assert_eq!(named_in("a {{secret:x}} {{ask:B}} {{secret:y.z}}\n{{secret:open").collect::<Vec<_>>(), ["x", "y.z"]);
        let dir = tempfile::tempdir().unwrap();
        let m = macros::Store::new(dir.path().to_path_buf());
        std::fs::create_dir_all(m.macros_dir()).unwrap();
        // One that does not read still uses what it names.
        std::fs::write(m.macros_dir().join("broken.toml"), "steps = {{secret:shared}}").unwrap();
        let s = Settings::parse("[group.lab]\nlogin_secret = \"shared\"\n[host.web]\nstartup = [\"su {{secret:root}}\"]\n").unwrap();
        let used = secrets(vec![("web".into(), "login-web".into()), ("db".into(), "shared".into())], &s, Some(&m));
        let used: Vec<(&str, String)> = used.iter().map(|u| (u.name.as_str(), u.uses.join(", "))).collect();
        assert_eq!(used, [("login-web", "web".into()), ("root", "web".into()), ("shared", "db, folder lab, macro broken".into())]);
    }
    #[test]
    fn a_name_another_host_took_meanwhile_is_not_deleted() {
        use secrets::Store as _;
        use std::sync::atomic::{AtomicBool, Ordering};
        /// Deleting the first, it waits so long that another host gets the second.
        struct Slow(secrets::MemoryStore, AtomicBool);
        impl secrets::Store for Slow {
            fn get(&self, name: &str) -> Result<Option<String>, String> {
                self.0.get(name)
            }
            fn set(&self, name: &str, value: &str) -> Result<(), String> {
                self.0.set(name, value)
            }
            fn delete(&self, name: &str) -> Result<(), String> {
                self.0.delete(name)?;
                if self.1.swap(true, Ordering::SeqCst) {
                    return Ok(());
                }
                self.0.set("key-web", "the new host's")
            }
        }
        let keychain = Slow(secrets::MemoryStore::default(), AtomicBool::new(false));
        for n in ["login-web", "key-web", "shared"] {
            keychain.set(n, "old").unwrap();
        }
        let shared = || Secret { name: "shared".into(), uses: vec!["db".into()] };
        let used = || Ok(if keychain.1.load(Ordering::SeqCst) { vec![shared(), Secret { name: "key-web".into(), uses: vec!["web".into()] }] } else { vec![shared()] });
        assert!(forget(&keychain, ["login-web", "key-web", "shared"].map(String::from), used).is_empty());
        let has = |n: &str| keychain.get(n).unwrap();
        assert_eq!((has("login-web"), has("key-web").as_deref(), has("shared").as_deref()), (None, Some("the new host's"), Some("old")));
        // Not known: it stays, and that is said.
        let left = forget(&keychain, ["shared".to_string()], || Err("hosts.toml does not read".into()));
        assert_eq!(left, ["shared: it is not known whether something else uses it: hosts.toml does not read"]);
        assert!(has("shared").is_some());
    }

    #[test]
    fn an_alias_in_a_file_that_does_not_read_uses_its_secret() {
        let dir = tempfile::tempdir().unwrap();
        let m = macros::Store::new(dir.path().to_path_buf());
        std::fs::write(m.aliases_path(), "[[alias]]\nname = \"up\"\nexpansion = \"login {{secret:login-web}}\"\n\n[[alias]\n").unwrap();
        assert!(m.load().aliases.is_empty());
        let used = secrets(Vec::new(), &Settings::default(), Some(&m));
        assert_eq!(used, [Secret { name: "login-web".into(), uses: vec!["aliases.toml".into()] }]);
    }
}
