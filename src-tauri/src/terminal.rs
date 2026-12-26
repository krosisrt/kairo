//! Tools › Run Selection in Terminal: run a piece of text in a terminal of this
//! app, or hand it to the terminal app chosen in Settings › Tools, which runs it
//! in a new window (or tab) of the user's own shell.
//!
//! In this app the text goes the way of `kairo run` (skein_gui_lib::control),
//! which decides whether the user is asked first.
//!
//! Terminal.app and iTerm2 are driven with AppleScript and the text is typed
//! into the new shell, as if pasted: it runs with the user's aliases and lands
//! in their history. Ghostty, WezTerm and kitty are started with a command:
//! an interactive login shell that shows the text, runs it from a temporary
//! file (owner-only, removed once read) and then stays open as a shell.
//!
//! The text goes as an argument (`argv` to AppleScript, a file to the others),
//! never pasted into a script's source, so nothing in it can change what the
//! launcher itself does.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::Manager;

/// A terminal Kairo knows how to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    Terminal,
    ITerm,
    Ghostty,
    WezTerm,
    Kitty,
    /// This app: a new tab, or a host or open tab chosen from its list.
    App,
}

impl Terminal {
    pub const ALL: [Terminal; 6] =
        [Terminal::App, Terminal::Terminal, Terminal::ITerm, Terminal::Ghostty, Terminal::WezTerm, Terminal::Kitty];

    pub fn id(self) -> &'static str {
        match self {
            Terminal::Terminal => "terminal",
            Terminal::ITerm => "iterm",
            Terminal::Ghostty => "ghostty",
            Terminal::WezTerm => "wezterm",
            Terminal::Kitty => "kitty",
            Terminal::App => "app",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Terminal::Terminal => "Terminal",
            Terminal::ITerm => "iTerm2",
            Terminal::Ghostty => "Ghostty",
            Terminal::WezTerm => "WezTerm",
            Terminal::Kitty => "kitty",
            Terminal::App => "This app",
        }
    }

    pub fn from_id(id: &str) -> Option<Terminal> {
        Terminal::ALL.into_iter().find(|t| t.id() == id)
    }

    /// The app bundle's file name.
    fn bundle(self) -> &'static str {
        match self {
            Terminal::Terminal => "Terminal.app",
            Terminal::ITerm => "iTerm.app",
            Terminal::Ghostty => "Ghostty.app",
            Terminal::WezTerm => "WezTerm.app",
            Terminal::Kitty => "kitty.app",
            Terminal::App => "",
        }
    }

    /// Whether it can open the text in a tab of a window already open.
    pub fn has_tabs(self) -> bool {
        matches!(self, Terminal::ITerm | Terminal::WezTerm)
    }
}

/// Where the shell starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartIn {
    /// The indexed folder holding the file (the file's own folder when none does).
    Workspace,
    /// The file's own folder.
    File,
}

#[derive(Debug, Deserialize)]
pub struct RunRequest {
    pub text: String,
    /// The document the text comes from; none for an unsaved one.
    pub path: Option<String>,
    pub terminal: String,
    /// A new tab when the terminal has a window open (iTerm2, WezTerm).
    #[serde(default)]
    pub tab: bool,
    pub start_in: StartIn,
    /// This app only: where to run; a new local tab when absent.
    #[serde(default)]
    pub place: Option<RunPlace>,
}

/// A terminal of this app.
#[derive(Debug, Deserialize)]
pub struct RunPlace {
    /// "new", or an open session's id.
    pub tab: String,
    /// A new tab's host; none is a shell of this computer.
    #[serde(default)]
    pub host: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TerminalInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub installed: bool,
    pub tabs: bool,
}

/// The text as it should run: line endings made `\n`, and blank lines at
/// either end dropped (a trailing newline would only add an empty prompt).
pub fn normalize(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let first = lines.iter().position(|l| !l.trim().is_empty());
    let last = lines.iter().rposition(|l| !l.trim().is_empty());
    match (first, last) {
        (Some(a), Some(b)) => lines[a..=b].join("\n"),
        _ => String::new(),
    }
}

/// `s` as one word for a POSIX shell (and fish): single quotes, with each
/// quote in it closed, escaped and reopened.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The folder the shell starts in: for `Workspace`, the deepest indexed folder
/// holding the file; else (or when none does) the file's own folder; the home
/// folder for an unsaved document.
pub fn working_dir(path: Option<&Path>, roots: &[PathBuf], start_in: StartIn, home: &Path) -> PathBuf {
    let Some(path) = path else { return home.to_path_buf() };
    if start_in == StartIn::Workspace {
        if let Some(root) = roots.iter().filter(|r| path.starts_with(r)).max_by_key(|r| r.components().count()) {
            return root.clone();
        }
    }
    path.parent().map(Path::to_path_buf).unwrap_or_else(|| home.to_path_buf())
}

/// What is typed into Terminal.app's or iTerm2's new shell: a `cd`, then the text.
pub fn typed_text(dir: &Path, text: &str) -> String {
    format!("cd -- {}\n{}", shell_quote(&dir.to_string_lossy()), text)
}

/// AppleScript for Terminal.app: `do script` opens a window and types `item 1`.
pub const TERMINAL_SCRIPT: &str = r#"on run argv
  tell application "Terminal"
    activate
    do script (item 1 of argv)
  end tell
end run"#;

/// AppleScript for iTerm2: a tab of the front window when `item 2` is "tab"
/// and a window is open, else a new window; then `item 1` is typed.
pub const ITERM_SCRIPT: &str = r#"on run argv
  tell application "iTerm"
    activate
    if (item 2 of argv) is "tab" and (count of windows) > 0 then
      tell current window to set t to (create tab with default profile)
      set s to current session of t
    else
      set s to current session of (create window with default profile)
    end if
    tell s to write text (item 1 of argv)
  end tell
end run"#;

/// The shell command the CLI-started terminals run: `$1` is the script file.
/// It shows the text (each line after "$ "), runs it in this shell, removes
/// the file and carries on as an ordinary shell.
pub fn wrapper(shell: &Path) -> (String, Vec<String>) {
    let fish = shell.file_name().is_some_and(|n| n == "fish");
    let body = if fish {
        r#"set -l f $argv[1]; sed 's/^/$ /' $f; source $f; rm -f -- $f; exec $SHELL -l"#
    } else {
        r#"f=$1; sed 's/^/$ /' "$f"; . "$f"; rm -f -- "$f"; exec "$SHELL" -l"#
    };
    // -l: a login shell, as a terminal starts one; -i: the user's interactive
    // setup (aliases, functions) applies to the text too.
    (shell.to_string_lossy().into_owned(), vec!["-l".into(), "-i".into(), "-c".into(), body.into(), "kairo-run".into()])
}

/// The arguments after `open -na <App> --args` for a CLI-started terminal.
pub fn cli_args(terminal: Terminal, dir: &Path, shell: &Path, script: &Path) -> Vec<String> {
    let (sh, mut sh_args) = wrapper(shell);
    sh_args.push(script.to_string_lossy().into_owned());
    let dir = dir.to_string_lossy().into_owned();
    let mut args: Vec<String> = match terminal {
        Terminal::Ghostty => vec![format!("--working-directory={dir}"), "-e".into()],
        Terminal::WezTerm => vec!["start".into(), "--cwd".into(), dir, "--".into()],
        Terminal::Kitty => vec!["--directory".into(), dir],
        Terminal::Terminal | Terminal::ITerm | Terminal::App => Vec::new(),
    };
    args.push(sh);
    args.extend(sh_args);
    args
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// The user's shell: `$SHELL`, else zsh (macOS's default).
fn user_shell() -> PathBuf {
    std::env::var_os("SHELL").filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/bin/zsh"))
}

/// Where a terminal's app is installed, if it is.
fn find_app(terminal: Terminal) -> Option<PathBuf> {
    let mut dirs = vec![PathBuf::from("/Applications"), PathBuf::from("/System/Applications/Utilities"), PathBuf::from("/Applications/Utilities")];
    dirs.push(home_dir().join("Applications"));
    dirs.into_iter().map(|d| d.join(terminal.bundle())).find(|p| p.is_dir())
}

/// The terminals Kairo can run text in, and which of them are installed.
#[tauri::command]
pub fn list_terminals() -> Vec<TerminalInfo> {
    Terminal::ALL
        .into_iter()
        .map(|t| {
            let installed = match t {
                Terminal::App => true,
                _ => cfg!(target_os = "macos") && find_app(t).is_some(),
            };
            TerminalInfo { id: t.id(), name: t.name(), installed, tabs: t.has_tabs() }
        })
        .collect()
}

/// Run `req.text` in a new window or tab of the chosen terminal. False: the user
/// said no in the sheet. Off the main thread: it waits for that answer.
#[tauri::command]
pub async fn run_in_terminal(window: tauri::WebviewWindow, req: RunRequest) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || run_blocking(&window, req)).await.map_err(|e| e.to_string())?
}

fn run_blocking(window: &tauri::WebviewWindow, req: RunRequest) -> Result<bool, String> {
    let terminal = Terminal::from_id(&req.terminal).ok_or_else(|| format!("Unknown terminal “{}”", req.terminal))?;
    let text = normalize(&req.text);
    if text.is_empty() {
        return Err("Nothing to run: the selection is empty.".into());
    }
    if skein_gui_lib::control::has_keys(&text) {
        return Err("Not run: the text has control characters in it, which a terminal takes as keys.".into());
    }
    let roots: Vec<PathBuf> = crate::commands::get_folders()
        .unwrap_or_default()
        .into_iter()
        .map(|f| PathBuf::from(f.path))
        .collect();
    let path = req.path.as_deref().map(Path::new);
    let mut dir = working_dir(path, &roots, req.start_in, &home_dir());
    // Typed too, by some: a folder whose name has control characters in it is no place to start.
    if !dir.is_dir() || dir.to_string_lossy().contains(char::is_control) {
        dir = home_dir();
    }
    if terminal == Terminal::App {
        let place = req.place.unwrap_or(RunPlace { tab: "new".into(), host: None });
        return skein_gui_lib::control::run_note(window.app_handle(), window.label(), place.tab, place.host, &dir, text);
    }
    launch(terminal, &dir, &text, req.tab)?;
    Ok(true)
}

#[cfg(target_os = "macos")]
fn launch(terminal: Terminal, dir: &Path, text: &str, tab: bool) -> Result<(), String> {
    use std::process::Command;
    let app = find_app(terminal).ok_or_else(|| format!("{} isn’t installed. Choose another terminal in Settings › Tools.", terminal.name()))?;
    let output = match terminal {
        Terminal::Terminal | Terminal::ITerm => {
            let script = if terminal == Terminal::Terminal { TERMINAL_SCRIPT } else { ITERM_SCRIPT };
            Command::new("/usr/bin/osascript")
                .arg("-e")
                .arg(script)
                .arg(typed_text(dir, text))
                .arg(if tab { "tab" } else { "window" })
                .output()
        }
        _ => {
            let file = write_script(text)?;
            let args = cli_args(terminal, dir, &user_shell(), &file);
            // WezTerm can open a tab in the window it already has.
            if tab && terminal == Terminal::WezTerm {
                let cli = app.join("Contents/MacOS/wezterm");
                let mut spawn = vec!["cli".to_string(), "spawn".into(), "--cwd".into(), dir.to_string_lossy().into_owned(), "--".into()];
                spawn.extend(args.iter().skip(4).cloned());
                if Command::new(&cli).args(&spawn).output().is_ok_and(|o| o.status.success()) {
                    let _ = Command::new("/usr/bin/open").arg("-a").arg(&app).status();
                    return Ok(());
                }
            }
            let out = Command::new("/usr/bin/open").arg("-na").arg(&app).arg("--args").args(&args).output();
            if !out.as_ref().is_ok_and(|o| o.status.success()) {
                let _ = std::fs::remove_file(&file);
            }
            out
        }
    }
    .map_err(|e| format!("Couldn’t start {}: {e}", terminal.name()))?;
    if output.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&output.stderr);
    // -1743: the user (or a past "Don't Allow") refused Kairo control of the terminal.
    if err.contains("-1743") || err.contains("Not authorized") {
        return Err(format!(
            "Kairo isn’t allowed to control {}. Allow it in System Settings › Privacy & Security › Automation.",
            terminal.name()
        ));
    }
    Err(format!("{} didn’t start: {}", terminal.name(), err.trim()))
}

#[cfg(not(target_os = "macos"))]
fn launch(terminal: Terminal, _dir: &Path, _text: &str, _tab: bool) -> Result<(), String> {
    Err(format!("Running in {} works on macOS only for now.", terminal.name()))
}

/// The text in a new owner-only file in the temporary folder, for a terminal
/// started with a command. The shell removes it once it has read it.
#[cfg(target_os = "macos")]
fn write_script(text: &str) -> Result<PathBuf, String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let file = std::env::temp_dir().join(format!("kairo-run-{}-{nanos}.sh", std::process::id()));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .map_err(|e| format!("Couldn’t write the text to run: {e}"))?;
    f.write_all(format!("{text}\n").as_bytes()).map_err(|e| format!("Couldn’t write the text to run: {e}"))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_drops_blank_edges_and_crlf() {
        assert_eq!(normalize("\n\n  ls -la\r\n echo hi \r\n\n"), "  ls -la\n echo hi ");
        assert_eq!(normalize("  \n\t\n"), "");
        assert_eq!(normalize("a\rb"), "a\nb");
    }

    #[test]
    fn quote_survives_single_quotes() {
        assert_eq!(shell_quote("/tmp/it's here"), r#"'/tmp/it'\''s here'"#);
        assert_eq!(shell_quote(""), "''");
    }

    #[test]
    fn working_dir_picks_deepest_root_then_folder_then_home() {
        let home = Path::new("/Users/me");
        let roots = vec![PathBuf::from("/w"), PathBuf::from("/w/app")];
        let file = Path::new("/w/app/src/main.rs");
        assert_eq!(working_dir(Some(file), &roots, StartIn::Workspace, home), PathBuf::from("/w/app"));
        assert_eq!(working_dir(Some(file), &roots, StartIn::File, home), PathBuf::from("/w/app/src"));
        assert_eq!(working_dir(Some(Path::new("/elsewhere/x.sh")), &roots, StartIn::Workspace, home), PathBuf::from("/elsewhere"));
        assert_eq!(working_dir(None, &roots, StartIn::Workspace, home), PathBuf::from("/Users/me"));
        // A sibling whose name starts like a root isn't inside it.
        assert_eq!(working_dir(Some(Path::new("/wx/a.sh")), &roots, StartIn::Workspace, home), PathBuf::from("/wx"));
    }

    #[test]
    fn typed_text_cds_first() {
        assert_eq!(typed_text(Path::new("/a b"), "make\nmake test"), "cd -- '/a b'\nmake\nmake test");
    }

    #[test]
    fn cli_args_per_terminal() {
        let (dir, sh, f) = (Path::new("/w"), Path::new("/bin/zsh"), Path::new("/t/k.sh"));
        let g = cli_args(Terminal::Ghostty, dir, sh, f);
        assert_eq!(&g[..3], ["--working-directory=/w", "-e", "/bin/zsh"]);
        assert_eq!(g.last().unwrap(), "/t/k.sh");
        assert_eq!(&g[3..6], ["-l", "-i", "-c"]);
        let w = cli_args(Terminal::WezTerm, dir, sh, f);
        assert_eq!(&w[..5], ["start", "--cwd", "/w", "--", "/bin/zsh"]);
        let k = cli_args(Terminal::Kitty, dir, sh, f);
        assert_eq!(&k[..3], ["--directory", "/w", "/bin/zsh"]);
    }

    #[test]
    fn fish_gets_its_own_wrapper() {
        let (_, args) = wrapper(Path::new("/opt/homebrew/bin/fish"));
        assert!(args[3].contains("$argv[1]"));
        let (_, args) = wrapper(Path::new("/bin/bash"));
        assert!(args[3].starts_with("f=$1;"));
    }

    #[test]
    fn ids_round_trip() {
        for t in Terminal::ALL {
            assert_eq!(Terminal::from_id(t.id()), Some(t));
        }
        assert_eq!(Terminal::from_id("xterm"), None);
    }
}
