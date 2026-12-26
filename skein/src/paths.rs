//! Where everything of the sessions half is kept, in one place: its files, its keychain entries,
//! its sockets and the ssh folder it reads and writes.
//!
//! The app says so once, with [`set`], before anything else runs. There is no default: until it
//! is set, every path here is `None` and the keychain refuses, so a tool or a test that forgets
//! can never reach a person's real files.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// Hosts, macros, queries, aliases, highlight rules, the connection store, and `logs/`.
    pub data: PathBuf,
    /// The keychain service every entry is under.
    pub service: String,
    /// The name of the folder of the sockets, in the user's runtime folder. Short: a socket's
    /// whole path has 104 bytes on macOS, and ssh adds 17 of its own while it opens one.
    pub sockets: String,
    /// The folder of the ssh `config`.
    pub ssh: PathBuf,
    /// `ssh` is not the user's `~/.ssh` (a copy of the app): every ssh is told so, see [`ssh_args`].
    pub own_ssh: bool,
}

static PLACE: OnceLock<Place> = OnceLock::new();

/// Says where, once for the life of the process. A second call changes nothing and gets `false`.
pub fn set(place: Place) -> bool {
    PLACE.set(place).is_ok()
}

pub fn get() -> Option<&'static Place> {
    PLACE.get()
}

/// A file or folder of ours in the data folder.
pub fn data(name: &str) -> Option<PathBuf> {
    get().map(|p| p.data.join(name))
}

/// What every `ssh` of ours that reads a config is started with, first. Nothing in the app itself:
/// ssh finds the user's own files. In a copy, its config and its list of known hosts, because
/// OpenSSH goes to the real `~/.ssh` whatever `HOME` says.
pub fn ssh_args() -> Vec<String> {
    match get() {
        Some(p) if p.own_ssh => own_ssh_args(&p.ssh),
        _ => Vec::new(),
    }
}

fn own_ssh_args(ssh: &Path) -> Vec<String> {
    let config = ssh.join("config");
    // A file that is not there is an error for `-F`.
    let config = if config.is_file() { config } else { PathBuf::from("/dev/null") };
    // Quoted: the option takes several files, and "Application Support" has a space.
    vec!["-F".into(), config.display().to_string(), "-o".into(), format!("UserKnownHostsFile=\"{}\"", ssh.join("known_hosts").display())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copys_ssh_reads_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let known = format!("UserKnownHostsFile=\"{}/known_hosts\"", dir.path().display());
        assert_eq!(own_ssh_args(dir.path()), ["-F", "/dev/null", "-o", &known]);
        std::fs::write(dir.path().join("config"), "Host a\n").unwrap();
        assert_eq!(own_ssh_args(dir.path())[1], dir.path().join("config").display().to_string());
    }

    /// No test of this crate sets a place, so this holds in whatever order they run.
    #[test]
    fn nothing_is_reachable_before_a_place_is_set() {
        use crate::secrets::Store;
        assert_eq!(super::get(), None);
        assert!(ssh_args().is_empty());
        assert_eq!(crate::settings::default_path(), None);
        assert_eq!(crate::rules::default_path(), None);
        assert_eq!(crate::macros::default_dir(), None);
        assert_eq!(crate::logging::LogConfig::default_root(), None);
        assert_eq!(crate::sshconfig::default_paths(), None);
        assert_eq!(crate::control::socket_path(), None);
        for refused in [crate::secrets::Keychain.get("a").map(drop), crate::secrets::Keychain.set("a", "1"), crate::secrets::Keychain.delete("a")] {
            assert!(refused.unwrap_err().contains("no keychain service"));
        }
    }
}
