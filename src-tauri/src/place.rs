//! Where the sessions half keeps its things (`skein_gui_lib::paths`), decided once at start.
//!
//! The released app on its own data gets the real ones: `sessions/` in Kairo's data folder, the
//! keychain service of its identifier, `~/.ssh`. Anything else, a build under another identifier
//! or one with `OCULUS_DATA_DIR` set, is a copy: its service, its sockets and even its ssh folder
//! come from its own data folder, so it can never reach a person's passwords or ssh config.

use oculus::config;
use skein_gui_lib::import::{self, Source};
use skein_gui_lib::paths::{self, Place};
use std::path::{Path, PathBuf};

pub fn set(id: &str) {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute());
    match (config::sessions_dir(), home) {
        (Ok(data), Some(home)) => {
            paths::set(place(id, data, &home, config::is_the_real_one()));
        }
        // Left unset, which refuses everything.
        _ => eprintln!("kairo: no data or home folder for the sessions"),
    }
}

/// Where the separate Skein app is, for the import. A copy looks in a folder `skein` of its own data
/// folder, where a made-up one can be put (`ci/made-up-skein.sh`), and never at the person's.
pub fn skein() -> Option<import::Place> {
    let real = config::is_the_real_one();
    let (settings, data) = if real { config::user_dirs()? } else { (config::data_dir().ok()?, config::data_dir().ok()?) };
    let mark = (!real).then(|| mark(&settings));
    Some(skein_in(&settings, &data, mark.as_deref(), config::schemes_dir().ok()?, config::themes_dir().ok()?))
}

fn skein_in(settings: &Path, data: &Path, mark: Option<&str>, schemes: PathBuf, themes: PathBuf) -> import::Place {
    let name = mark.map_or("skein".to_string(), |m| format!("skein-{m}"));
    let from = Source { data: settings.join("skein"), logs: data.join("skein").join("logs") };
    import::Place { from, service: name.clone(), sockets: name, schemes, themes }
}

fn place(id: &str, data: PathBuf, home: &Path, real: bool) -> Place {
    if real {
        return Place { data, service: id.into(), sockets: "kairo".into(), ssh: home.join(".ssh"), own_ssh: false };
    }
    let mark = mark(&data);
    Place { service: format!("{id}.{mark}"), sockets: format!("kairo-{mark}"), ssh: data.join("ssh"), own_ssh: true, data }
}

/// Eight characters that stand for a folder, the same at every start (FNV-1a).
fn mark(folder: &Path) -> String {
    let hash = folder.as_os_str().as_encoded_bytes().iter().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193));
    format!("{hash:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/home/u";

    fn real() -> Place {
        place(config::APP_ID, "/data/oculus/sessions".into(), Path::new(HOME), true)
    }

    #[test]
    fn the_identifier_is_the_configs() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], config::APP_ID);
    }

    #[test]
    fn the_app_itself() {
        let p = real();
        assert_eq!((p.service.as_str(), p.sockets.as_str()), ("com.kairo.app", "kairo"));
        assert_eq!((p.ssh.as_path(), p.own_ssh), (Path::new("/home/u/.ssh"), false));
    }

    /// Another identifier, or the real one on another data folder: nothing is shared.
    #[test]
    fn a_copy_shares_nothing_with_it() {
        let real = real();
        for (id, data) in [("com.kairo.next", "/data/com.kairo.next/oculus/sessions"), (config::APP_ID, "/tmp/x/sessions")] {
            let p = place(id, data.into(), Path::new(HOME), false);
            assert_ne!(p.service, real.service);
            assert_ne!(p.sockets, real.sockets);
            assert_eq!((p.ssh.clone(), p.own_ssh), (Path::new(data).join("ssh"), true));
            assert_eq!(p, place(id, data.into(), Path::new(HOME), false), "the same at every start");
        }
    }

    /// A copy's import can only reach a Skein inside the copy's own folder.
    #[test]
    fn the_import_reads_the_real_skein_in_the_app_itself_only() {
        let of = |settings: &str, data: &str, mark| skein_in(Path::new(settings), Path::new(data), mark, "/s".into(), "/t".into());
        let real = of("/home/u/.config", "/home/u/.local/share", None);
        assert_eq!(real.from, Source { data: "/home/u/.config/skein".into(), logs: "/home/u/.local/share/skein/logs".into() });
        assert_eq!((real.service.as_str(), real.sockets.as_str()), ("skein", "skein"));
        let copy = of("/tmp/x", "/tmp/x", Some("0a0b0c0d"));
        assert_eq!(copy.from, Source { data: "/tmp/x/skein".into(), logs: "/tmp/x/skein/logs".into() });
        assert_eq!((copy.service.as_str(), copy.sockets.as_str()), ("skein-0a0b0c0d", "skein-0a0b0c0d"));
    }

    /// `$TMPDIR` on macOS has 49 characters, a socket's path 104 bytes, and ssh adds 17.
    #[test]
    fn a_tunnels_socket_fits() {
        let p = place(config::APP_ID, "/tmp/x/sessions".into(), Path::new(HOME), false);
        assert!(49 + p.sockets.len() + "/t-99999-1234567".len() + 17 < 104);
    }
}
