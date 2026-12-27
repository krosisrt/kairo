//! The `kairo` command on a Mac (Settings, General, Command line). The Linux package brings its
//! own; an app dragged to Applications can't, so Kairo writes a small script where every shell
//! looks, and takes it away again. A `kairo` that isn't Kairo's is never replaced or deleted.

use serde::Serialize;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const PLACE: &str = "/usr/local/bin/kairo";
/// The line that says a file is ours.
const MARK: &str = "# Written by Kairo (Settings, General, Command line)";

#[derive(Serialize, Debug, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum State {
    None,
    Installed,
    /// Ours, of another copy or version of Kairo.
    Old,
    /// Another program's.
    Other,
}

#[derive(Serialize)]
pub struct Status {
    state: State,
    path: &'static str,
}

/// `s` as one word of a shell.
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The script: Kairo's commands go to its program, in the caller's folder and with its exit code;
/// files, or nothing, open the app as Finder does, so the shell doesn't wait for it.
fn script(app: &str) -> String {
    let app = quoted(app);
    format!(
        r#"#!/bin/sh
{MARK}
app={app}
bin="$app/Contents/MacOS/oculus-gui"
if [ ! -x "$bin" ]; then
  echo "kairo: $app is not there any more. Install the command again in Kairo's Settings, General." >&2
  exit 1
fi
case "${{1-}}" in
  run | --version | -V | --help | -h) exec "$bin" "$@" ;;
  list) [ $# -gt 1 ] || exec "$bin" list ;;
  --new-window)
    "$bin" list >/dev/null 2>&1
    [ $? -eq 3 ] || exec "$bin" "$@"
    exec /usr/bin/open -a "$app"
    ;;
esac
for f do
  shift
  case "$f" in /*) ;; *) f="$PWD/$f" ;; esac
  set -- "$@" "$f"
done
exec /usr/bin/open -a "$app" "$@"
"#
    )
}

fn state(path: &Path, script: &str) -> State {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => State::None,
        Ok(m) if m.is_file() => match std::fs::read_to_string(path) {
            Ok(s) if s == script => State::Installed,
            Ok(s) if s.lines().any(|l| l == MARK) => State::Old,
            _ => State::Other,
        },
        _ => State::Other,
    }
}

/// First in each line: the system's own programs, whatever the PATH that Kairo was started with.
const SYSTEM: &str = "PATH=/usr/bin:/bin:/usr/sbin:/sbin; set -e";

/// What the shell does to write it. It looks again whose the file is: time has passed, and it may
/// run as root.
fn install_line(path: &Path, script: &str) -> String {
    let dir = path.parent().unwrap_or(Path::new("/")).to_string_lossy();
    let file = path.to_string_lossy();
    format!(
        "{SYSTEM}; {}; mkdir -p {dir}; n=$(mktemp {new}); printf %s {text} > \"$n\"; chmod 755 \"$n\"; mv -f \"$n\" {file}",
        only_ours(&file),
        dir = quoted(&dir),
        new = quoted(&format!("{file}.XXXXXX")),
        text = quoted(script),
        file = quoted(&file),
    )
}

fn remove_line(path: &Path) -> String {
    let file = path.to_string_lossy();
    format!("{SYSTEM}; {}; rm -f {}", only_ours(&file), quoted(&file))
}

fn only_ours(file: &str) -> String {
    let (f, mark) = (quoted(file), quoted(MARK));
    format!("if [ -L {f} ] || {{ [ -e {f} ] && ! grep -qxF {mark} {f}; }}; then echo \"another program's kairo is there\" >&2; exit 1; fi")
}

/// Runs a line as the user, or, where the user may not write, as an administrator: macOS asks for
/// the password. False when the user said no.
fn sh(line: &str, admin: bool) -> Result<bool, String> {
    let mut cmd;
    if admin {
        // The line is an argument, not AppleScript text: nothing in it can be read as script.
        cmd = std::process::Command::new("/usr/bin/osascript");
        cmd.args(["-e", "on run argv", "-e", "do shell script (item 1 of argv) with prompt \"Kairo wants to change its command in /usr/local/bin.\" with administrator privileges", "-e", "end run", line]);
    } else {
        cmd = std::process::Command::new("/bin/sh");
        cmd.args(["-c", line]);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&out.stderr);
    match out.status.success() {
        true => Ok(true),
        // userCanceledErr
        false if admin && said.contains("(-128)") => Ok(false),
        false => Err(said.trim().to_string()),
    }
}

/// Whether the user can make files in the nearest folder of `path` that is there.
fn writable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Some(dir) = path.ancestors().skip(1).find(|d| d.is_dir()) else { return false };
    std::ffi::CString::new(dir.as_os_str().as_bytes()).is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0)
}

/// The app this runs in. None on Linux, and in a build that isn't an app.
fn app() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    std::env::current_exe().ok().and_then(|exe| crate::windows::app_bundle(&exe))
}

/// An app run from its disk image, or that macOS runs from a hidden copy, is gone later.
fn passing(app: &Path) -> bool {
    app.starts_with("/Volumes") || app.to_string_lossy().contains("/AppTranslocation/")
}

fn status_of(app: &Path) -> Status {
    Status { state: state(Path::new(PLACE), &script(&app.to_string_lossy())), path: PLACE }
}

/// None where Kairo has no such command to write.
#[tauri::command(async)]
pub fn shell_command_status() -> Option<Status> {
    app().map(|a| status_of(&a))
}

#[tauri::command(async)]
pub fn shell_command_install() -> Result<Status, String> {
    let app = app().ok_or("this copy of Kairo is not an app")?;
    if passing(&app) {
        return Err("Move Kairo to the Applications folder and open it from there first.".into());
    }
    let place = Path::new(PLACE);
    sh(&install_line(place, &script(&app.to_string_lossy())), !writable(place))?;
    Ok(status_of(&app))
}

#[tauri::command(async)]
pub fn shell_command_remove() -> Result<Status, String> {
    let app = app().ok_or("this copy of Kairo is not an app")?;
    let place = Path::new(PLACE);
    sh(&remove_line(place), !writable(place))?;
    Ok(status_of(&app))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    /// An app whose program says what it was given, in a folder with a quote and a space.
    fn an_app(dir: &Path) -> PathBuf {
        let app = dir.join("It's Kairo.app");
        let bin = app.join("Contents/MacOS");
        std::fs::create_dir_all(&bin).unwrap();
        let bin = bin.join("oculus-gui");
        std::fs::write(&bin, "#!/bin/sh\nprintf '[%s]' \"$@\"\nexit 4\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        app
    }

    #[test]
    fn it_is_written_run_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let app = an_app(dir.path());
        let text = script(&app.to_string_lossy());
        let kairo = dir.path().join("a bin/kairo");
        assert_eq!(state(&kairo, &text), State::None);
        assert!(writable(&kairo));
        assert_eq!(sh(&install_line(&kairo, &text), false), Ok(true));
        assert_eq!(state(&kairo, &text), State::Installed);
        let out = Command::new(&kairo).args(["run", "--tab", "new", "--", "echo 'two words'"]).output().unwrap();
        assert_eq!((String::from_utf8_lossy(&out.stdout).as_ref(), out.status.code()), ("[run][--tab][new][--][echo 'two words']", Some(4)));
        // Of another copy: replaced by this one's.
        assert_eq!(state(&kairo, &script("/Applications/Kairo.app")), State::Old);
        assert_eq!(sh(&install_line(&kairo, &script("/Applications/Kairo.app")), false), Ok(true));
        // The app is gone: said.
        let out = Command::new(&kairo).arg("notes.md").output().unwrap();
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("/Applications/Kairo.app is not there"));
        assert_eq!(sh(&remove_line(&kairo), false), Ok(true));
        assert_eq!(state(&kairo, &text), State::None);
    }

    #[test]
    fn another_programs_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (kairo, theirs) = (dir.path().join("kairo"), dir.path().join("theirs"));
        std::fs::write(&theirs, "#!/bin/sh\n").unwrap();
        for link in [false, true] {
            let _ = std::fs::remove_file(&kairo);
            if link { std::os::unix::fs::symlink(&theirs, &kairo).unwrap() } else { std::fs::copy(&theirs, &kairo).map(|_| ()).unwrap() }
            assert_eq!(state(&kairo, "x"), State::Other);
            assert!(sh(&install_line(&kairo, "x"), false).unwrap_err().contains("another program"));
            assert!(sh(&remove_line(&kairo), false).is_err());
            assert_eq!(std::fs::read_to_string(&kairo).unwrap(), "#!/bin/sh\n");
        }
    }

    /// The line may run as root: a program of the same name, where the user's PATH looks first, is not taken.
    #[test]
    fn only_the_systems_programs_are_run() {
        let dir = tempfile::tempdir().unwrap();
        let (theirs, ran, kairo) = (dir.path().join("theirs"), dir.path().join("ran"), dir.path().join("bin/kairo"));
        std::fs::create_dir(&theirs).unwrap();
        for name in ["grep", "mkdir", "mktemp", "chmod", "mv", "rm"] {
            let p = theirs.join(name);
            std::fs::write(&p, format!("#!/bin/sh\necho {name} >> '{}'\nPATH=/usr/bin:/bin exec {name} \"$@\"\n", ran.display())).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = format!("{}:/usr/bin:/bin", theirs.display());
        for line in [install_line(&kairo, "x"), install_line(&kairo, &script("/Applications/Kairo.app")), remove_line(&kairo)] {
            let _ = Command::new("/bin/sh").args(["-c", &line]).env("PATH", &path).output().unwrap();
        }
        assert_eq!(std::fs::read_to_string(&ran).unwrap_or_default(), "");
    }

    #[test]
    fn a_copy_that_will_not_stay_is_known() {
        assert!(passing(Path::new("/Volumes/Kairo/Kairo.app")));
        assert!(passing(Path::new("/private/var/folders/x/T/AppTranslocation/AB/d/Kairo.app")));
        assert!(!passing(Path::new("/Applications/Kairo.app")));
    }
}
