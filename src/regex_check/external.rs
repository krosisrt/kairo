//! Installed languages: found on disk, run as a child process with a driver
//! script. The pattern, flags and text go in on stdin (never through a shell);
//! one JSON object comes back. Each run is killed when its time is up.
//!
//! Some macOS commands are placeholders that pop up an "install" dialog
//! when started (`/usr/bin/java` without a JDK). Those are never run: languages are found
//! by checking for real files.

use super::{Engine, Flags, Raw, RawMatch, RawOutcome, Unit};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const PL: &str = include_str!("drivers/driver.pl");
const JAVA: &str = include_str!("drivers/Driver.java");
const CS: &str = include_str!("drivers/driver.cs");

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    pub engine: Engine,
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    /// Why it wasn't found, or a note about what was.
    pub note: String,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn is_file(p: &Path) -> bool {
    p.metadata().map(|m| m.is_file()).unwrap_or(false)
}

/// Every directory on PATH, then the usual install places (a Mac app's PATH is short).
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        dirs.push(PathBuf::from(d));
    }
    let h = home();
    for d in [".pyenv/shims", ".asdf/shims", ".dotnet", ".local/bin"] {
        dirs.push(h.join(d));
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    dirs
}

/// Placeholders macOS ships that ask to install something when started.
fn is_mac_placeholder(p: &Path) -> bool {
    cfg!(target_os = "macos") && matches!(p.to_str(), Some("/usr/bin/java" | "/usr/bin/javac"))
}

fn candidates(engine: Engine) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let named = |names: &[&str], out: &mut Vec<PathBuf>| {
        for d in search_dirs() {
            for n in names {
                out.push(d.join(n));
            }
        }
    };
    match engine {
        Engine::Perl => named(&["perl"], &mut out),
        Engine::Java => {
            if let Some(jh) = std::env::var_os("JAVA_HOME") {
                out.push(PathBuf::from(jh).join("bin/java"));
            }
            if cfg!(target_os = "macos") {
                // java_home answers without a dialog, unlike /usr/bin/java.
                if let Some(p) = run_quiet(Path::new("/usr/libexec/java_home"), &[]) {
                    out.push(PathBuf::from(p.trim()).join("bin/java"));
                }
                out.push(PathBuf::from("/opt/homebrew/opt/openjdk/bin/java"));
                out.push(PathBuf::from("/usr/local/opt/openjdk/bin/java"));
            }
            named(&["java"], &mut out);
        }
        Engine::Dotnet => {
            out.push(PathBuf::from("/usr/local/share/dotnet/dotnet"));
            named(&["dotnet"], &mut out);
        }
        _ => {}
    }
    out
}

/// Run a command briefly and return its stdout (or stderr, for `java -version`), if it succeeded.
fn run_quiet(cmd: &Path, args: &[&str]) -> Option<String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                let mut err = String::new();
                child.stdout.take()?.read_to_string(&mut out).ok()?;
                if let Some(mut e) = child.stderr.take() {
                    let _ = e.read_to_string(&mut err);
                }
                if !status.success() {
                    return None;
                }
                return Some(if out.trim().is_empty() { err } else { out });
            }
            Ok(None) if started.elapsed() > Duration::from_secs(3) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return None,
        }
    }
}

fn version_of(engine: Engine, bin: &Path) -> Option<String> {
    let first_line = |s: String| s.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
    match engine {
        Engine::Perl => run_quiet(bin, &["-e", "printf 'Perl %vd', $^V"]),
        Engine::Java => run_quiet(bin, &["-version"]).map(first_line),
        Engine::Dotnet => run_quiet(bin, &["--version"]).map(|v| format!(".NET SDK {}", first_line(v))),
        _ => None,
    }
}

fn not_found_note(engine: Engine) -> String {
    match engine {
        Engine::Perl => "No perl found.".into(),
        Engine::Java => "No Java found: set JAVA_HOME or install a JDK (Java 20 or later).".into(),
        Engine::Dotnet => "No dotnet found: install the .NET 10 SDK.".into(),
        _ => String::new(),
    }
}

/// Found languages, by engine and chosen path (versions take a process start each).
fn cache() -> &'static Mutex<HashMap<(Engine, Option<String>), Detected>> {
    static C: OnceLock<Mutex<HashMap<(Engine, Option<String>), Detected>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The native helper shipped with the app for Java or .NET, if there is one:
/// next to the app's executable (where Tauri puts bundled helpers), or in
/// KAIRO_REGEX_HELPERS (tests).
fn bundled_helper(engine: Engine) -> Option<PathBuf> {
    let name = match engine {
        Engine::Java => "kairo-regex-java",
        Engine::Dotnet => "kairo-regex-dotnet",
        _ => return None,
    };
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("KAIRO_REGEX_HELPERS") {
        dirs.push(PathBuf::from(d));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        dirs.push(d);
    }
    dirs.into_iter().map(|d| d.join(name)).find(|p| is_file(p))
}

/// Find an installed language: the chosen path when given, else the usual places.
pub fn detect(engine: Engine, chosen: Option<&str>) -> Detected {
    let key = (engine, chosen.map(String::from));
    if let Some(d) = cache().lock().ok().and_then(|c| c.get(&key).cloned()) {
        return d;
    }
    if chosen.map_or(true, |p| p.trim().is_empty()) {
        if let Some(helper) = bundled_helper(engine) {
            let d = Detected {
                engine,
                found: true,
                path: Some(helper.display().to_string()),
                version: Some(match engine {
                    Engine::Java => "Java (built into Kairo)".into(),
                    _ => ".NET (built into Kairo)".into(),
                }),
                note: "built in".into(),
            };
            if let Ok(mut c) = cache().lock() {
                c.insert(key, d.clone());
            }
            return d;
        }
    }
    let paths: Vec<PathBuf> = match chosen {
        Some(p) if !p.trim().is_empty() => vec![PathBuf::from(p.trim())],
        _ => candidates(engine),
    };
    let mut d = Detected { engine, found: false, path: None, version: None, note: not_found_note(engine) };
    for p in paths {
        if !is_file(&p) || is_mac_placeholder(&p) {
            continue;
        }
        let version = version_of(engine, &p);
        if version.is_none() {
            continue;
        }
        if engine == Engine::Java {
            // The driver asks a match for its names (Matcher.namedGroups, Java 20). `version "21.0.1"`.
            let major = version.as_deref().and_then(|v| v.split('"').nth(1)?.split(['.', '-', '+']).next()?.parse::<u32>().ok());
            if major.is_some_and(|m| m < 20) {
                d.note = format!("Found {} at {}, but the checker needs Java 20 or later.", version.unwrap_or_default(), p.display());
                continue;
            }
        }
        if engine == Engine::Dotnet {
            // File-based programs (`dotnet run file.cs`) need .NET 10.
            let major = version.as_deref().and_then(|v| v.trim_start_matches(".NET SDK ").split('.').next()?.parse::<u32>().ok());
            if major.map_or(true, |m| m < 10) {
                d.note = format!("Found {} at {}, but the checker needs .NET 10 or later.", version.unwrap_or_default(), p.display());
                continue;
            }
        }
        d = Detected { engine, found: true, path: Some(p.display().to_string()), version, note: String::new() };
        break;
    }
    if let Ok(mut c) = cache().lock() {
        c.insert(key, d.clone());
    }
    d
}

/// Where the Java and .NET drivers are written (they run from a file): our own data folder, as another
/// user of the computer could put theirs in a shared temporary one.
fn driver_file(name: &str, content: &str) -> std::io::Result<PathBuf> {
    let dir = crate::config::data_dir().map_err(std::io::Error::other)?.join("regex-drivers");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(content) {
        std::fs::write(&path, content)?;
    }
    Ok(path)
}

#[derive(Deserialize)]
struct Reply {
    ok: bool,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    at: Option<usize>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    names: Option<Vec<Option<String>>>,
    #[serde(default)]
    matches: Vec<(usize, usize, Vec<Option<(usize, usize)>>)>,
    #[serde(default)]
    total: usize,
    #[serde(default)]
    more: bool,
    #[serde(default)]
    replaced: Option<String>,
    #[serde(default, rename = "replaceError")]
    replace_error: Option<String>,
}

/// What one run may take: as asked, or longer where every start takes long.
fn time_for(engine: Engine, asked: Duration, built_in: bool) -> Duration {
    asked.max(Duration::from_secs(match engine {
        Engine::Java | Engine::Dotnet if built_in => 2,
        // A single-file program is compiled on every start.
        Engine::Java => 8,
        // The first run builds the program; later runs reuse it.
        Engine::Dotnet => 30,
        _ => 0,
    }))
}

/// How long to wait for `run`, which stops the program itself: its time, and some to look for it.
pub(super) fn wait_for(engine: Engine, asked: Duration) -> Duration {
    time_for(engine, asked, false) + Duration::from_secs(4)
}

pub(crate) fn run(
    engine: Engine,
    pattern: &str,
    flags: Flags,
    text: &str,
    replace: Option<&str>,
    chosen: Option<&str>,
    timeout: Duration,
) -> RawOutcome {
    let found = detect(engine, chosen);
    let (true, Some(bin)) = (found.found, found.path.clone()) else {
        return RawOutcome::NotInstalled { hint: found.note };
    };
    let version = found.version.clone().unwrap_or_default();
    let bin = PathBuf::from(bin);
    let mut cmd = Command::new(&bin);
    let built_in = found.note == "built in";
    let timeout = time_for(engine, timeout, built_in);
    let unit = match engine {
        Engine::Perl => {
            cmd.args(["-e", PL]);
            Unit::CodePoints
        }
        // The helper shipped with the app is the driver itself.
        Engine::Java | Engine::Dotnet if built_in => Unit::Utf16,
        Engine::Java => match driver_file("Driver.java", JAVA) {
            Ok(p) => {
                cmd.arg(p);
                Unit::Utf16
            }
            Err(e) => return RawOutcome::Failed { version, message: format!("could not write the Java driver: {e}") },
        },
        Engine::Dotnet => match driver_file("driver.cs", CS) {
            Ok(p) => {
                cmd.arg("run").arg(p);
                Unit::Utf16
            }
            Err(e) => return RawOutcome::Failed { version, message: format!("could not write the .NET driver: {e}") },
        },
        _ => return RawOutcome::Failed { version, message: "not an installed-language engine".into() },
    };
    let flag_str: String = [('i', flags.i), ('m', flags.m), ('s', flags.s), ('x', flags.x), ('u', flags.u)]
        .iter()
        .filter(|(_, on)| *on)
        .map(|(c, _)| *c)
        .collect();
    let mut input = Vec::with_capacity(text.len() + pattern.len() + 16);
    for part in [pattern, &flag_str, replace.unwrap_or(""), if replace.is_some() { "1" } else { "0" }] {
        input.extend_from_slice(part.as_bytes());
        input.push(0);
    }
    input.extend_from_slice(text.as_bytes());

    let mut child = match cmd
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("DOTNET_NOLOGO", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return RawOutcome::Failed { version, message: format!("could not start {}: {e}", bin.display()) },
    };
    // Write and read on their own threads, so a full pipe never blocks the wait.
    let mut stdin = child.stdin.take().expect("piped stdin");
    std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let mut stdout = child.stdout.take().expect("piped stdout");
    let out_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let mut stderr = child.stderr.take().expect("piped stderr");
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return RawOutcome::Stopped {
                    version,
                    reason: format!("still running after {:.1} s (start-up included); the process was stopped", timeout.as_secs_f64()),
                };
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return RawOutcome::Failed { version, message: e.to_string() },
        }
    }
    let out = out_reader.join().unwrap_or_default();
    let err = err_reader.join().unwrap_or_default();
    let line = out.lines().rev().find(|l| l.trim_start().starts_with('{')).unwrap_or("");
    let reply: Reply = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(_) => {
            let detail = if err.trim().is_empty() { out.trim() } else { err.trim() };
            let detail: String = detail.chars().take(600).collect();
            return RawOutcome::Failed { version, message: format!("the {} driver gave no result: {detail}", found.version.unwrap_or_default()) };
        }
    };
    let version = reply.version.clone().unwrap_or(version);
    if !reply.ok {
        let message = reply.message.unwrap_or_default();
        return match reply.kind.as_deref() {
            Some("stopped") => RawOutcome::Stopped { version, reason: message },
            Some("rejected") => RawOutcome::Rejected { version, message, at: reply.at },
            _ => RawOutcome::Failed { version, message },
        };
    }
    let names = reply.names.unwrap_or_default();
    let raw = Raw {
        version,
        matches: reply.matches.into_iter().map(|(start, end, groups)| RawMatch { start, end, groups }).collect(),
        total: reply.total,
        more: reply.more,
        replaced: match (reply.replaced, reply.replace_error) {
            (Some(r), _) => Some(r),
            (None, Some(e)) => Some(format!("(the replacement failed: {e})")),
            _ => None,
        },
        names,
    };
    RawOutcome::Ok(raw, unit)
}
