//! Secrets in the OS keychain only, never in a file (D8, DESIGN §8): macOS Keychain, the
//! Secret Service on Linux (GNOME Keyring, KWallet). Entries live under the app's
//! service ([`crate::paths`]) and a name the user picks; the files hold only the name.
//!
//! Without a keychain (a Linux machine with no Secret Service), [`Keychain::available`] says why
//! and secrets are off; nothing falls back to a file.

use crate::macros::is_secret_name;

/// Where secrets are kept. The OS keychain in the app; a map in tests.
pub trait Store: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    fn delete(&self, name: &str) -> Result<(), String>;
}

/// Held from the choice of a name until the store says whose it is, and while one that nothing uses is deleted:
/// so that what is deleted for one host is not what was just kept for another. Never with the store's lock held.
pub fn naming() -> std::sync::MutexGuard<'static, ()> {
    static NAMING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    NAMING.lock().unwrap_or_else(|e| e.into_inner())
}

/// The name that only tries whether the keychain answers.
const PROBE: &str = "skein-probe";

/// The OS keychain.
#[derive(Default)]
pub struct Keychain;

impl Keychain {
    fn entry(name: &str) -> Result<keyring::Entry, String> {
        if !is_secret_name(name) {
            return Err(format!("{name:?} is not a secret name (letters, digits, . _ - @)"));
        }
        let place = crate::paths::get().ok_or("no keychain service is set")?;
        keyring::Entry::new(&place.service, name).map_err(|e| e.to_string())
    }

    /// Whether the keychain can be used: reading an entry that does not exist must say so,
    /// not fail.
    pub fn available(&self) -> Result<(), String> {
        match Self::entry(PROBE)?.get_password() {
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("the keychain is not available: {e}")),
        }
    }

    /// The names of what is stored, in order; never a value, so the keychain asks nothing.
    pub fn names(&self) -> Result<Vec<String>, String> {
        let place = crate::paths::get().ok_or("no keychain service is set")?;
        Ok(sorted(accounts(&place.service)?))
    }
}

/// What the app stored, in order, each once: not the entry that only tries the keychain, nor one
/// another program put there under a name that can't be used here.
fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.retain(|n| n != PROBE && is_secret_name(n));
    names.sort();
    names.dedup();
    names
}

/// The accounts of a service in the keychain.
#[cfg(target_os = "macos")]
fn accounts(service: &str) -> Result<Vec<String>, String> {
    use security_framework::item::{ItemClass, ItemSearchOptions, Limit};
    /// `errSecItemNotFound`: nothing is stored.
    const NOT_FOUND: i32 = -25300;
    let mut search = ItemSearchOptions::new();
    search.class(ItemClass::generic_password()).service(service).load_attributes(true).limit(Limit::All);
    match search.search() {
        Ok(found) => Ok(found.iter().filter_map(|i| i.simplify_dict()?.remove("acct")).collect()),
        Err(e) if e.code() == NOT_FOUND => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(target_os = "linux")]
fn accounts(service: &str) -> Result<Vec<String>, String> {
    use secret_service::{blocking::SecretService, EncryptionType};
    let keychain = SecretService::connect(EncryptionType::Plain).map_err(|e| e.to_string())?;
    let found = keychain.search_items([("service", service)].into()).map_err(|e| e.to_string())?;
    let mut names = Vec::new();
    for item in found.unlocked.iter().chain(&found.locked) {
        // One deleted meanwhile is left out.
        names.extend(item.get_attributes().ok().and_then(|mut a| a.remove("username")));
    }
    Ok(names)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn accounts(_service: &str) -> Result<Vec<String>, String> {
    Err("the names can't be listed on this system".into())
}

impl Store for Keychain {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        match Self::entry(name)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        if value.is_empty() {
            return Err("an empty secret".into());
        }
        Self::entry(name)?.set_password(value).map_err(|e| e.to_string())
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// A password of another app of ours, by its service: only read. On macOS the system asks the user
/// first, and a no is an error.
pub fn read_of(service: &str, name: &str) -> Result<Option<String>, String> {
    if !is_secret_name(name) {
        return Err(format!("{name:?} is not a secret name (letters, digits, . _ - @)"));
    }
    match keyring::Entry::new(service, name).map_err(|e| e.to_string())?.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// A store in memory, for tests.
#[derive(Default)]
pub struct MemoryStore(std::sync::Mutex<std::collections::HashMap<String, String>>);

impl Store for MemoryStore {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(name).cloned())
    }
    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(name.into(), value.into());
        Ok(())
    }
    fn delete(&self, name: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked_before_the_keychain_is_touched() {
        assert!(Keychain.get("two words").unwrap_err().contains("not a secret name"));
        assert!(Keychain.set("", "x").is_err());
    }

    #[test]
    fn the_names_are_in_order_each_once() {
        let names = ["web", "skein-probe", "db", "two words", "web"].map(String::from).to_vec();
        assert_eq!(sorted(names), ["db", "web"]);
    }

    #[test]
    fn memory_store() {
        let s = MemoryStore::default();
        assert_eq!(s.get("a").unwrap(), None);
        s.set("a", "1").unwrap();
        assert_eq!(s.get("a").unwrap().as_deref(), Some("1"));
        s.delete("a").unwrap();
        assert_eq!(s.get("a").unwrap(), None);
    }
}
