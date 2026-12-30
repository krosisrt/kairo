//! SFTP (SKEIN-24, docs/sftp/PLAN.md): a host's files over the system `ssh`'s sftp subsystem.
//! `ssh -s <host> sftp` is the pipe (D2: the user's whole config, agents and logins, as for the
//! tabs); Skein speaks the protocol over its stdin and stdout with russh-sftp's client.
//!
//! Remote paths are POSIX strings (`/var/log`); local ones `Path`s. Transfers copy in chunks,
//! report their progress and stop when asked; a target that exists is a choice
//! ([`Exists`]), never overwritten silently.
//!
//! A file comes under its name only when it is whole: until then it is beside it, under a name of
//! its own ([`part_name`]). Written straight, as it once was, are only: another account's file (a new
//! one would be ours), what is no plain file, and a place that takes no other name or no rename (a
//! folder one may not write in, a drop box).

use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::{File as RemoteFile, Metadata};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::{OpenFlags, StatusCode};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};

/// One entry of a remote folder.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub link: bool,
    pub size: u64,
    /// Seconds since 1970, when the server says.
    pub modified: Option<u64>,
    /// The mode bits, when the server says.
    pub mode: Option<u32>,
}

/// What to do when the target of a transfer exists already.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Exists {
    /// Stop with [`Failure::Exists`], so the user is asked.
    Ask,
    Replace,
    /// `name 2.ext`, `name 3.ext`…
    Keep,
    Skip,
}

/// Why a step failed.
#[derive(Debug, PartialEq)]
pub enum Failure {
    /// The target exists (with [`Exists::Ask`]): its name.
    Exists(String),
    Stopped,
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Exists(n) => write!(f, "{n} exists already"),
            Failure::Stopped => write!(f, "stopped"),
            Failure::Other(e) => f.write_str(e),
        }
    }
}

pub(crate) fn other(e: impl std::fmt::Display) -> Failure {
    Failure::Other(e.to_string())
}

/// A folder's order in the Files panel: folders first, then by name (case aside). FTP lists in
/// the same order (`crate::ftp`, SKEIN-41).
pub(crate) fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
}

// ----- The shell reporting its directory (SKEIN-37) -----

/// The first line of what Kairo adds to a shell's startup file: how it knows the lines are there.
pub const OSC7_MARK: &str = "# Added by Kairo: report the current directory (OSC 7), for its Files panel to follow.";
/// The same line of Skein, and of Kairo before 1.14.0. The lines under it do the same.
const OSC7_MARK_BEFORE: &str = "# Added by Skein: report the current directory (OSC 7), for its Files panel to follow.";
/// Whether a startup file has the lines, under either name.
fn has_osc7(rc: &str) -> bool {
    [OSC7_MARK, OSC7_MARK_BEFORE].iter().any(|m| rc.contains(m))
}

/// The startup file under the home and the lines that make `shell` (a login shell's name, `bash`
/// or `zsh`) report its directory at each prompt; None for another shell.
pub fn osc7_lines(shell: &str) -> Option<(&'static str, String)> {
    let body = match shell {
        "bash" => (
            ".bashrc",
            r#"__kairo_osc7() { printf '\033]7;file://%s%s\033\\' "$HOSTNAME" "$PWD"; }
case ";${PROMPT_COMMAND};" in *";__kairo_osc7;"*) ;; *) PROMPT_COMMAND="__kairo_osc7${PROMPT_COMMAND:+;$PROMPT_COMMAND}" ;; esac"#,
        ),
        "zsh" => (
            ".zshrc",
            r#"__kairo_osc7() { printf '\033]7;file://%s%s\033\\' "$HOST" "$PWD" }
autoload -Uz add-zsh-hook && add-zsh-hook precmd __kairo_osc7"#,
        ),
        _ => return None,
    };
    Some((body.0, format!("{OSC7_MARK}\n{}\n", body.1)))
}

/// The login shell's name (`bash`) of the user whose home is `home`, from the text of the host's
/// `/etc/passwd` (`name:x:uid:gid:gecos:home:shell`).
pub fn login_shell(passwd: &str, home: &str) -> Option<String> {
    let home = home.trim_end_matches('/');
    passwd.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() >= 7 && f[5].trim_end_matches('/') == home).then(|| base_name(f[6].trim()).to_string()).filter(|s| !s.is_empty())
    })
}

/// What [`Remote::setup_osc7`] did.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "done", rename_all = "lowercase")]
pub enum Osc7Setup {
    /// The lines were added to `file`.
    Added { file: String },
    /// `file` had them already.
    There { file: String },
}

/// A startup file read before an append: anything larger is not one Skein should touch.
const RC_MAX: u64 = 1024 * 1024;

/// The ssh command line: the sftp subsystem, keep-alive, a login that may ask (askpass).
/// `config`: an ssh config file (tests); none reads the user's own.
pub fn ssh_args(host: &str, config: Option<&Path>) -> Result<Vec<String>, String> {
    ssh_args_with(host, config, &[])
}

/// [`ssh_args`] with a Skein-only host's fields as `-o` options first (`crate::connect`).
pub fn ssh_args_with(host: &str, config: Option<&Path>, options: &[(String, String)]) -> Result<Vec<String>, String> {
    if host.is_empty() || host.starts_with('-') || host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("{host:?} is not a host"));
    }
    let mut a: Vec<String> = match config {
        Some(c) => vec!["-F".into(), c.display().to_string()],
        None => crate::paths::ssh_args(),
    };
    a.push("-s".into());
    for (k, v) in options {
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric()) || v.chars().any(|c| c.is_control()) {
            return Err(format!("ssh option {k:?}: not one"));
        }
        a.extend(["-o".into(), format!("{k}={v}")]);
    }
    for o in ["BatchMode=no", "ServerAliveInterval=15", "ServerAliveCountMax=3"] {
        a.extend(["-o".into(), o.into()]);
    }
    a.extend([host.into(), "sftp".into()]);
    Ok(a)
}

/// A remote path joined with a name.
pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// The last part of a remote path.
pub fn base_name(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

/// `name 2.ext`, `name 3.ext`…: the `n`th name for a copy that keeps both.
pub fn numbered(name: &str, n: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} {n}.{ext}"),
        _ => format!("{name} {n}"),
    }
}

/// The name a file has while it is on its way, or while it steps aside: `name.1a2b3c4d.kairo-part`,
/// told from every other one's by what is in the middle.
pub(crate) fn part_name(name: &str) -> String {
    // A name may have 255 bytes on most disks, 143 on an encrypted one.
    let cut = (0..=name.len().min(100)).rev().find(|i| name.is_char_boundary(*i)).unwrap_or(0);
    let some = crate::askpass::token().unwrap_or_else(|_| format!("{:08x}", std::process::id()));
    format!("{}.{}.kairo-part", &name[..cut], &some[..8])
}

/// The same on a host: hidden, so that nothing there takes it for one of its files.
pub(crate) fn remote_part(path: &str) -> String {
    let (dir, name) = split(path);
    join(dir, &format!(".{}", part_name(name)))
}

/// A remote path's folder and last part.
fn split(path: &str) -> (&str, &str) {
    match path.trim_end_matches('/').rsplit_once('/') {
        Some(("", name)) => ("/", name),
        Some((dir, name)) => (dir, name),
        None => (".", path),
    }
}

/// What an upload says that ended while it wrote straight over a file.
pub(crate) fn half_written(name: &str, why: &Failure) -> Failure {
    other(format!("{why}; {name} on the host is incomplete now: upload it again"))
}

/// What an upload says whose hidden file could not be taken away again.
pub(crate) fn left_behind(why: Failure, part: &str) -> Failure {
    match why {
        Failure::Other(e) => other(format!("{e}; an incomplete file may be left on the host: {}", base_name(part))),
        why => why,
    }
}

/// What an upload says when it does not know whether the old file stepped aside.
pub(crate) fn maybe_aside(why: &Failure, aside: &str) -> Failure {
    other(format!("{why}; the file that was there may be called {} now", base_name(aside)))
}

/// A local file on its way: beside its place until it is whole, gone if it never is.
pub(crate) struct Landing {
    pub file: tokio::fs::File,
    part: PathBuf,
    to: PathBuf,
    landed: bool,
}

impl Landing {
    pub async fn open(to: &Path) -> Result<Landing, Failure> {
        let name = to.file_name().and_then(|n| n.to_str()).ok_or_else(|| other("not a file name"))?;
        let part = to.with_file_name(part_name(name));
        let mut new = tokio::fs::File::options();
        new.write(true).create_new(true);
        // Never open to more people than the one it may replace, not while it comes either.
        #[cfg(unix)]
        if let Ok(m) = std::fs::metadata(to) {
            use std::os::unix::fs::PermissionsExt;
            new.mode((m.permissions().mode() & 0o777) | 0o200);
        }
        let file = new.open(&part).await.map_err(other)?;
        Ok(Landing { file, part, to: to.to_path_buf(), landed: false })
    }

    /// Whole: it gets its name, or, when that was taken meanwhile and is not to be replaced
    /// (`over`), the next free one. Returns where it is.
    pub async fn land(mut self, over: bool) -> Result<PathBuf, Failure> {
        self.file.flush().await.map_err(other)?;
        if over {
            // Through a link, to the file it leads to; with the permissions that one had.
            let to = std::fs::canonicalize(&self.to).unwrap_or_else(|_| self.to.clone());
            if let Ok(m) = std::fs::metadata(&to) {
                let _ = std::fs::set_permissions(&self.part, m.permissions());
            }
            std::fs::rename(&self.part, &to).map_err(other)?;
            self.landed = true;
            return Ok(self.to.clone());
        }
        let (dir, name) = (self.to.parent().unwrap_or(Path::new("")).to_path_buf(), self.to.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string());
        let mut to = self.to.clone();
        for n in 2.. {
            // A second name for the file: the one way that never replaces another.
            match std::fs::hard_link(&self.part, &to) {
                Ok(()) => break, // the first name goes with `self`
                Err(_) if std::fs::symlink_metadata(&to).is_ok() => to = dir.join(numbered(&name, n)),
                // A disk without such names (exFAT).
                Err(_) => {
                    std::fs::rename(&self.part, &to).map_err(other)?;
                    self.landed = true;
                    break;
                }
            }
        }
        Ok(to)
    }
}

impl Drop for Landing {
    fn drop(&mut self) {
        if !self.landed {
            let _ = std::fs::remove_file(&self.part);
        }
    }
}

/// What to do when the name a file is meant for has been taken by the time it is whole.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Taken {
    Replace,
    /// The next free name.
    Next,
    Refuse,
}

impl From<Exists> for Taken {
    fn from(e: Exists) -> Taken {
        match e {
            Exists::Replace => Taken::Replace,
            Exists::Keep => Taken::Next,
            Exists::Ask | Exists::Skip => Taken::Refuse,
        }
    }
}

/// A host's files: the ssh process and the SFTP session over it.
pub struct Remote {
    session: SftpSession,
    child: Mutex<Option<Child>>,
    stderr: Arc<Mutex<String>>,
}

const CHUNK: usize = 64 * 1024;
const LOGIN_WAIT_SECS: u64 = 330;
const REQUEST_SECS: u64 = 30;

impl Remote {
    /// Starts `ssh -s <host> sftp` with `env` (Skein's askpass, DESIGN §8) and opens the session.
    pub async fn connect(host: &str, config: Option<&Path>, env: &[(String, String)]) -> Result<Remote, String> {
        Self::connect_with(host, config, env, &[]).await
    }

    /// [`Remote::connect`] for a host Skein runs with its own fields (`crate::connect`).
    pub async fn connect_with(host: &str, config: Option<&Path>, env: &[(String, String)], options: &[(String, String)]) -> Result<Remote, String> {
        let mut child = Command::new("ssh")
            .args(ssh_args_with(host, config, options)?)
            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("ssh: {e}"))?;
        let stderr = Arc::new(Mutex::new(String::new()));
        if let Some(mut err) = child.stderr.take() {
            let keep = stderr.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                while let Ok(n) = err.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    let mut k = keep.lock().unwrap_or_else(|p| p.into_inner());
                    k.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if k.len() > 4096 {
                        let cut = (k.len() - 4096..k.len()).find(|i| k.is_char_boundary(*i)).unwrap_or(0);
                        k.drain(..cut);
                    }
                }
            });
        }
        let (Some(out), Some(inp)) = (child.stdout.take(), child.stdin.take()) else {
            return Err("ssh: no pipes".into());
        };
        // The first request waits for the login (Skein's dialog waits 300 s for an answer); the
        // others get 30 s each.
        let cfg = russh_sftp::client::Config { request_timeout_secs: LOGIN_WAIT_SECS, ..Default::default() };
        match SftpSession::new_with_config(tokio::io::join(out, inp), cfg).await {
            Ok(session) => {
                session.set_timeout(REQUEST_SECS);
                Ok(Remote { session, child: Mutex::new(Some(child)), stderr })
            }
            Err(e) => {
                // ssh's own reason (a refused login, an unknown host) says more than the protocol's.
                let _ = child.wait().await;
                let said = last_line(&stderr.lock().unwrap_or_else(|p| p.into_inner()));
                Err(if said.is_empty() { format!("sftp: {e}") } else { said })
            }
        }
    }

    /// The folder a login starts in.
    pub async fn home(&self) -> Result<String, Failure> {
        self.session.canonicalize(".").await.map_err(other)
    }

    pub async fn canonical(&self, path: &str) -> Result<String, Failure> {
        self.session.canonicalize(path).await.map_err(other)
    }

    /// A folder's entries: folders first, then by name (case aside); `.` and `..` left out.
    pub async fn list(&self, path: &str) -> Result<Vec<Entry>, Failure> {
        let dir = self.session.read_dir(path).await.map_err(other)?;
        let mut out: Vec<Entry> = dir
            .map(|e| {
                let m = e.metadata();
                let name = e.file_name();
                Entry { name, dir: m.is_dir(), link: m.is_symlink(), size: m.size.unwrap_or(0), modified: m.mtime.map(u64::from), mode: m.permissions }
            })
            .filter(|e| e.name != "." && e.name != "..")
            .collect();
        // A link to a folder opens as one.
        for e in out.iter_mut().filter(|e| e.link) {
            if let Ok(m) = self.session.metadata(join(path, &e.name)).await {
                e.dir = m.is_dir();
            }
        }
        sort(&mut out);
        Ok(out)
    }

    /// Whether the name is taken, by a link that leads nowhere too. No answer is an error, never a no.
    pub async fn exists(&self, path: &str) -> Result<bool, Failure> {
        Ok(self.at(path).await?.is_some())
    }

    /// What is at `path`, a link itself; None when the server says that nothing is.
    async fn at(&self, path: &str) -> Result<Option<Metadata>, Failure> {
        match self.session.symlink_metadata(path).await {
            Ok(m) => Ok(Some(m)),
            Err(SftpError::Status(s)) if s.status_code == StatusCode::NoSuchFile => Ok(None),
            // Some servers have one word for every failure: the folder's list knows.
            Err(SftpError::Status(s)) if matches!(s.status_code, StatusCode::Failure | StatusCode::OpUnsupported) => {
                let (dir, name) = split(path);
                let mut list = self.session.read_dir(dir).await.map_err(other)?;
                Ok(list.find(|e| e.file_name() == name).map(|e| e.metadata()))
            }
            Err(e) => Err(other(e)),
        }
    }

    /// A small text file's contents (at most `max` bytes, else an error).
    pub async fn read_text(&self, path: &str, max: u64) -> Result<String, Failure> {
        let m = self.session.metadata(path).await.map_err(other)?;
        if m.size.unwrap_or(0) > max {
            return Err(other(format!("{path} is larger than {max} bytes")));
        }
        let bytes = self.session.read(path).await.map_err(other)?;
        String::from_utf8(bytes).map_err(|_| other(format!("{path} is not text")))
    }

    /// Adds `text` at the end of the file at `path`, created when missing.
    pub async fn append(&self, path: &str, text: &str) -> Result<(), Failure> {
        let mut f = self
            .session
            .open_with_flags(path, OpenFlags::WRITE | OpenFlags::APPEND | OpenFlags::CREATE)
            .await
            .map_err(other)?;
        f.write_all(text.as_bytes()).await.map_err(other)?;
        f.shutdown().await.map_err(other)?;
        Ok(())
    }

    /// Makes the login shell report its directory at each prompt (SKEIN-37: the Files panel's
    /// "Set it up", asked first): the lines of [`osc7_lines`] at the end of `~/.bashrc` or
    /// `~/.zshrc`, unless they are there already. The shell is the login shell `/etc/passwd`
    /// gives for this home.
    pub async fn setup_osc7(&self) -> Result<Osc7Setup, String> {
        let home = self.home().await.map_err(|e| e.to_string())?;
        let passwd = self.read_text("/etc/passwd", RC_MAX).await.map_err(|e| format!("/etc/passwd: {e}"))?;
        let shell = login_shell(&passwd, &home).ok_or("Kairo cannot tell this account's login shell (it is not in /etc/passwd)")?;
        let (rc, lines) = osc7_lines(&shell).ok_or_else(|| format!("Kairo can set this up for bash and zsh; this account's shell is {shell}"))?;
        let path = join(&home, rc);
        let file = format!("~/{rc}");
        let before = if self.exists(&path).await.map_err(|e| e.to_string())? { self.read_text(&path, RC_MAX).await.map_err(|e| e.to_string())? } else { String::new() };
        if has_osc7(&before) {
            return Ok(Osc7Setup::There { file });
        }
        let lead = if before.is_empty() || before.ends_with("\n\n") { "" } else if before.ends_with('\n') { "\n" } else { "\n\n" };
        self.append(&path, &format!("{lead}{lines}")).await.map_err(|e| e.to_string())?;
        Ok(Osc7Setup::Added { file })
    }

    pub async fn mkdir(&self, path: &str) -> Result<(), Failure> {
        self.session.create_dir(path).await.map_err(other)
    }

    pub async fn rename(&self, from: &str, to: &str) -> Result<(), Failure> {
        if self.exists(to).await? {
            return Err(Failure::Exists(base_name(to).into()));
        }
        self.session.rename(from, to).await.map_err(other)
    }

    /// Deletes a file, or a folder with everything in it.
    pub async fn remove(&self, path: &str) -> Result<(), Failure> {
        let m = self.session.symlink_metadata(path).await.map_err(other)?;
        if !m.is_dir() {
            return self.session.remove_file(path).await.map_err(other);
        }
        // Depth first, without recursion in async: a stack of folders, emptied then removed.
        let mut stack = vec![(path.to_string(), false)];
        while let Some((dir, seen)) = stack.pop() {
            if seen {
                self.session.remove_dir(&dir).await.map_err(other)?;
                continue;
            }
            stack.push((dir.clone(), true));
            for e in self.list_raw(&dir).await? {
                let p = join(&dir, &e.name);
                if e.dir && !e.link {
                    stack.push((p, false));
                } else {
                    self.session.remove_file(&p).await.map_err(other)?;
                }
            }
        }
        Ok(())
    }

    /// As [`Remote::list`], links not followed.
    async fn list_raw(&self, path: &str) -> Result<Vec<Entry>, Failure> {
        let dir = self.session.read_dir(path).await.map_err(other)?;
        Ok(dir
            .map(|e| {
                let m = e.metadata();
                Entry { name: e.file_name(), dir: m.is_dir(), link: m.is_symlink(), size: m.size.unwrap_or(0), modified: None, mode: None }
            })
            .filter(|e| e.name != "." && e.name != "..")
            .collect())
    }

    /// Where a remote target goes under `exists`: its path, or None to skip.
    async fn remote_target(&self, dir: &str, name: &str, exists: Exists) -> Result<Option<String>, Failure> {
        let p = join(dir, name);
        if !self.exists(&p).await? {
            return Ok(Some(p));
        }
        match exists {
            Exists::Ask => Err(Failure::Exists(name.into())),
            Exists::Replace => Ok(Some(p)),
            Exists::Skip => Ok(None),
            Exists::Keep => {
                for n in 2.. {
                    let q = join(dir, &numbered(name, n));
                    if !self.exists(&q).await? {
                        return Ok(Some(q));
                    }
                }
                unreachable!()
            }
        }
    }

    /// Uploads a local file or folder into the remote folder `dir`. `progress` gets the bytes
    /// sent so far. Returns the remote path, or None when skipped.
    pub async fn upload(&self, local: &Path, dir: &str, exists: Exists, progress: &(dyn Fn(u64) + Sync), stop: &AtomicBool) -> Result<Option<String>, Failure> {
        let name = local.file_name().and_then(|n| n.to_str()).ok_or_else(|| other("not a file name"))?.to_string();
        let Some(target) = self.remote_target(dir, &name, exists).await? else { return Ok(None) };
        let mut sent = 0u64;
        // Whether this server renames: known after the first file.
        let mut renames = false;
        if !local.is_dir() {
            return self.put_file(local, &target, exists.into(), &mut renames, 0, progress, stop).await.map(|(_, at)| Some(at));
        }
        if !self.exists(&target).await? {
            self.mkdir(&target).await?;
        }
        let mut stack = vec![(local.to_path_buf(), target.clone())];
        while let Some((from, to)) = stack.pop() {
            for e in std::fs::read_dir(&from).map_err(other)?.flatten() {
                let Some(n) = e.file_name().to_str().map(str::to_string) else { continue };
                let p = e.path();
                let q = join(&to, &n);
                let t = e.file_type().map_err(other)?;
                if t.is_dir() {
                    if !self.exists(&q).await? {
                        self.mkdir(&q).await?;
                    }
                    stack.push((p, q));
                } else if t.is_file() {
                    sent += self.put_file(&p, &q, exists.into(), &mut renames, sent, progress, stop).await?.0;
                }
            }
        }
        Ok(Some(target))
    }

    /// Sends one file to `to`: beside it, then in its place (above). Returns its bytes and where it is.
    #[allow(clippy::too_many_arguments)]
    async fn put_file(&self, from: &Path, to: &str, taken: Taken, renames: &mut bool, before: u64, progress: &(dyn Fn(u64) + Sync), stop: &AtomicBool) -> Result<(u64, String), Failure> {
        let mut src = tokio::fs::File::open(from).await.map_err(other)?;
        let mut to = to.to_string();
        let mut old = if taken == Taken::Replace { self.at(&to).await? } else { None };
        if old.as_ref().is_some_and(|m| m.is_symlink()) {
            // The file the link leads to, as a write through it would: the link stays.
            to = self.canonical(&to).await?;
            old = self.at(&to).await?;
        }
        let name = base_name(&to).to_string();
        if let Some(m) = &old {
            if m.is_dir() {
                return Err(other(format!("{name} is a folder on the host")));
            }
            // One that may not be written is not replaced either, though its folder would let us.
            if plain(m) {
                self.session.open_with_flags(&to, OpenFlags::WRITE).await.map_err(other)?.close().await.map_err(other)?;
            }
        }
        let beside = if old.as_ref().is_none_or(plain) { self.open_beside(&to, old.as_ref(), renames).await? } else { None };
        let Some((mut dst, part)) = beside else {
            let mut dst = self.session.create(&to).await.map_err(other)?;
            let sent = match self.send(&mut src, &mut dst, before, progress, stop).await {
                Ok(n) => dst.shutdown().await.map(|()| n).map_err(other),
                Err(e) => Err(e),
            };
            return match sent {
                Ok(n) => Ok((n, to)),
                Err(e) if old.is_some() => Err(half_written(&name, &e)),
                Err(e) => {
                    drop(dst);
                    self.clear(&to).await;
                    Err(e)
                }
            };
        };
        let sent = match self.send(&mut src, &mut dst, before, progress, stop).await {
            Ok(n) => {
                if let Some(mode) = old.as_ref().and_then(|m| m.permissions) {
                    let mut m = Metadata::empty();
                    m.permissions = Some(mode & 0o7777);
                    let _ = dst.set_metadata(m).await;
                }
                dst.shutdown().await.map(|()| n).map_err(other)
            }
            Err(e) => Err(e),
        };
        drop(dst);
        let done = match sent {
            Ok(n) => self.settle(&part, &to, taken).await.map(|at| (n, at)),
            Err(e) => Err(e),
        };
        match done {
            Err(e) if !self.clear(&part).await => Err(left_behind(e, &part)),
            done => done,
        }
    }

    /// Removes what a transfer leaves, if the connection still stands.
    async fn clear(&self, path: &str) -> bool {
        self.ended().is_none() && self.session.remove_file(path).await.is_ok()
    }

    /// The bytes of one file, in chunks.
    async fn send(&self, src: &mut tokio::fs::File, dst: &mut RemoteFile, before: u64, progress: &(dyn Fn(u64) + Sync), stop: &AtomicBool) -> Result<u64, Failure> {
        let mut buf = vec![0u8; CHUNK];
        let mut n = 0u64;
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(Failure::Stopped);
            }
            let k = src.read(&mut buf).await.map_err(other)?;
            if k == 0 {
                return Ok(n);
            }
            dst.write_all(&buf[..k]).await.map_err(other)?;
            n += k as u64;
            progress(before + n);
        }
    }

    /// A new, empty file beside `to`, open, and its path; None when `to` can only be written straight.
    /// The first of an upload is renamed once while it is empty: a server that does not rename is
    /// found out before anything is sent.
    async fn open_beside(&self, to: &str, old: Option<&Metadata>, renames: &mut bool) -> Result<Option<(RemoteFile, String)>, Failure> {
        let mut part = remote_part(to);
        let mut like = Metadata::empty();
        // Never open to more people than the old one, not for a moment either.
        like.permissions = old.and_then(|m| m.permissions).map(|m| (m & 0o777) | 0o200);
        let new = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
        let mut dst = match self.session.open_with_flags_and_attributes(&part, new, like).await {
            Ok(f) => f,
            Err(SftpError::Status(s)) if old.is_none() || matches!(s.status_code, StatusCode::PermissionDenied | StatusCode::OpUnsupported) => return Ok(None),
            Err(e) => return Err(other(e)),
        };
        if !*renames {
            dst.close().await.map_err(other)?;
            let second = remote_part(to);
            match self.session.rename(&part, &second).await {
                Ok(()) => *renames = true,
                Err(SftpError::Status(_)) => {
                    self.clear(&part).await;
                    return Ok(None);
                }
                Err(e) => return Err(other(e)),
            }
            part = second;
            dst = match self.session.open_with_flags(&part, OpenFlags::WRITE).await {
                Ok(f) => f,
                Err(e) => {
                    self.clear(&part).await;
                    return Err(other(e));
                }
            };
        }
        if let Some(m) = old {
            if !self.same_owner(&dst, m).await {
                let _ = dst.close().await;
                self.clear(&part).await;
                return Ok(None);
            }
        }
        Ok(Some((dst, part)))
    }

    /// Whether the new file belongs to whom the old one does, or could be given to them.
    async fn same_owner(&self, new: &RemoteFile, old: &Metadata) -> bool {
        let theirs = |m: &Metadata| (old.uid.is_none() || m.uid == old.uid) && (old.gid.is_none() || m.gid == old.gid);
        let Ok(m) = new.metadata().await else { return true };
        if m.uid.is_none() || theirs(&m) {
            return true;
        }
        let mut give = Metadata::empty();
        (give.uid, give.gid) = (old.uid, old.gid);
        let _ = new.set_metadata(give).await;
        new.metadata().await.is_ok_and(|m| theirs(&m))
    }

    /// The whole file gets its name. Returns where it is.
    async fn settle(&self, part: &str, to: &str, taken: Taken) -> Result<String, Failure> {
        if taken == Taken::Replace {
            // In one step, where the server can (OpenSSH).
            if self.session.posix_rename(part, to).await.map_err(other)? {
                return Ok(to.into());
            }
        }
        let mut to = to.to_string();
        loop {
            // Asked first: some servers rename over a file without a word.
            let e = if taken != Taken::Replace && self.exists(&to).await? {
                Failure::Exists(base_name(&to).into())
            } else {
                let Err(e) = self.session.rename(part, &to).await else { return Ok(to) };
                if !self.exists(&to).await? {
                    return Err(other(e));
                }
                other(e)
            };
            let (dir, name) = split(&to);
            match taken {
                Taken::Refuse => return Err(Failure::Exists(name.into())),
                Taken::Next => {
                    let first = to.clone();
                    let Some(next) = self.remote_target(dir, name, Exists::Keep).await? else { return Err(e) };
                    if next == first {
                        return Err(e);
                    }
                    to = next;
                }
                // The old one steps aside, and comes back if the new one does not take its place.
                Taken::Replace => {
                    let aside = remote_part(&to);
                    self.session.rename(&to, &aside).await.map_err(|e| match &e {
                        russh_sftp::client::error::Error::Status(_) => other(e),
                        _ => maybe_aside(&other(e), &aside),
                    })?;
                    if let Err(e) = self.session.rename(part, &to).await {
                        return Err(match self.session.rename(&aside, &to).await {
                            Ok(()) => other(e),
                            Err(_) => other(format!("{e}; the file that was there is now called {}", base_name(&aside))),
                        });
                    }
                    let _ = self.session.remove_file(&aside).await;
                    return Ok(to);
                }
            }
        }
    }

    /// Downloads a remote file or folder into the local folder `dir` (a copy that keeps both
    /// when the name is taken, as browsers do, unless `exists` says otherwise). Returns the
    /// local path, or None when skipped.
    pub async fn download(&self, remote: &str, dir: &Path, exists: Exists, progress: &(dyn Fn(u64) + Sync), stop: &AtomicBool) -> Result<Option<PathBuf>, Failure> {
        let name = base_name(remote);
        if name.is_empty() || name == "." || name == ".." || name.contains('/') {
            return Err(other("not a file name"));
        }
        let Some(target) = local_target(dir, name, exists)? else { return Ok(None) };
        let m = self.session.metadata(remote).await.map_err(other)?;
        let over = exists == Exists::Replace;
        let mut got = 0u64;
        if m.is_dir() {
            std::fs::create_dir_all(&target).map_err(other)?;
            let mut stack = vec![(remote.to_string(), target.clone())];
            while let Some((from, to)) = stack.pop() {
                for e in self.list(&from).await? {
                    // A name from the server never leaves the folder it is put in.
                    if e.name.contains('/') || e.name == "." || e.name == ".." {
                        continue;
                    }
                    let p = join(&from, &e.name);
                    let q = to.join(&e.name);
                    if e.dir && !e.link {
                        std::fs::create_dir_all(&q).map_err(other)?;
                        stack.push((p, q));
                    } else if !e.link {
                        got += self.get_file(&p, &q, over, got, progress, stop).await?.0;
                    }
                }
            }
        } else {
            return self.get_file(remote, &target, over, 0, progress, stop).await.map(|(_, at)| Some(at));
        }
        Ok(Some(target))
    }

    /// Receives one file, beside its place until it is whole. Returns its bytes and where it is.
    async fn get_file(&self, from: &str, to: &Path, over: bool, before: u64, progress: &(dyn Fn(u64) + Sync), stop: &AtomicBool) -> Result<(u64, PathBuf), Failure> {
        let mut src = self.session.open(from).await.map_err(other)?;
        let mut dst = Landing::open(to).await?;
        let mut buf = vec![0u8; CHUNK];
        let mut n = 0u64;
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(Failure::Stopped);
            }
            let k = src.read(&mut buf).await.map_err(other)?;
            if k == 0 {
                break;
            }
            dst.file.write_all(&buf[..k]).await.map_err(other)?;
            n += k as u64;
            progress(before + n);
        }
        Ok((n, dst.land(over).await?))
    }

    /// The total size of a remote file or folder, for a transfer's progress.
    pub async fn size_of(&self, path: &str) -> Result<u64, Failure> {
        let m = self.session.metadata(path).await.map_err(other)?;
        if !m.is_dir() {
            return Ok(m.size.unwrap_or(0));
        }
        let mut total = 0u64;
        let mut stack = vec![path.to_string()];
        while let Some(dir) = stack.pop() {
            for e in self.list_raw(&dir).await? {
                if e.dir && !e.link {
                    stack.push(join(&dir, &e.name));
                } else if !e.link {
                    total += e.size;
                }
            }
        }
        Ok(total)
    }

    /// Whether the connection has ended, and why.
    pub fn ended(&self) -> Option<String> {
        let mut c = self.child.lock().unwrap_or_else(|p| p.into_inner());
        match c.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) | None => {
                let said = last_line(&self.stderr.lock().unwrap_or_else(|p| p.into_inner()));
                Some(if said.is_empty() { "the connection ended".into() } else { said })
            }
            _ => None,
        }
    }

    /// Ends the session and its ssh.
    pub async fn close(&self) {
        let _ = self.session.close().await;
        let child = self.child.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(mut c) = child {
            let _ = c.kill().await;
        }
    }
}

/// A file with nothing special about it (or a server that does not say what it is).
fn plain(m: &Metadata) -> bool {
    m.permissions.is_none_or(|p| p & 0o170000 == 0) || m.is_regular()
}

/// The total size of a local file or folder.
pub fn local_size(path: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(path) else { return 0 };
    if m.is_file() {
        return m.len();
    }
    if !m.is_dir() {
        return 0;
    }
    std::fs::read_dir(path).map(|d| d.flatten().map(|e| local_size(&e.path())).sum()).unwrap_or(0)
}

/// Where a local target goes under `exists`.
pub(crate) fn local_target(dir: &Path, name: &str, exists: Exists) -> Result<Option<PathBuf>, Failure> {
    let p = dir.join(name);
    if !p.exists() {
        return Ok(Some(p));
    }
    match exists {
        Exists::Ask => Err(Failure::Exists(name.into())),
        Exists::Replace => Ok(Some(p)),
        Exists::Skip => Ok(None),
        Exists::Keep => Ok((2..).map(|n| dir.join(numbered(name, n))).find(|q| !q.exists())),
    }
}

fn last_line(text: &str) -> String {
    text.lines().map(str::trim).rev().find(|l| !l.is_empty()).unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_shell_from_passwd() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\npg:x:1001:1001:Postgres,,,:/home/pg:/usr/bin/zsh\nweb:x:1002:1002::/srv/web/:/bin/sh\nbad line\n";
        assert_eq!(login_shell(passwd, "/home/pg").as_deref(), Some("zsh"));
        assert_eq!(login_shell(passwd, "/root").as_deref(), Some("bash"));
        assert_eq!(login_shell(passwd, "/srv/web").as_deref(), Some("sh"));
        assert_eq!(login_shell(passwd, "/home/nobody"), None);
    }

    #[test]
    fn the_lines_for_bash_and_zsh() {
        let (rc, bash) = osc7_lines("bash").unwrap();
        assert_eq!(rc, ".bashrc");
        assert!(bash.starts_with(OSC7_MARK) && bash.contains("PROMPT_COMMAND") && bash.contains(r"\033]7;file://"), "{bash}");
        assert!(bash.ends_with('\n'));
        let (rc, zsh) = osc7_lines("zsh").unwrap();
        assert_eq!(rc, ".zshrc");
        assert!(zsh.contains("add-zsh-hook precmd __kairo_osc7"), "{zsh}");
        assert!(has_osc7(&bash) && has_osc7(&zsh) && !has_osc7("alias ll='ls -l'\n"));
        assert!(has_osc7("# Added by Skein: report the current directory (OSC 7), for its Files panel to follow.\n"), "set up by Skein: not added again");
        assert!(osc7_lines("fish").is_none() && osc7_lines("sh").is_none());
    }

    #[test]
    fn the_command_line() {
        assert_eq!(
            ssh_args("prod", None).unwrap(),
            ["-s", "-o", "BatchMode=no", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3", "prod", "sftp"]
        );
        assert!(ssh_args("-oProxyCommand=x", None).is_err());
        assert!(ssh_args("a b", None).is_err());
        assert_eq!(ssh_args("h", Some(Path::new("/c"))).unwrap()[..2], ["-F", "/c"]);
        let o = [("HostName".to_string(), "10.0.0.5".to_string())];
        let a = ssh_args_with("nas", None, &o).unwrap();
        assert_eq!(a[..3], ["-s", "-o", "HostName=10.0.0.5"]);
        assert_eq!(a[a.len() - 2..], ["nas", "sftp"]);
        assert!(ssh_args_with("nas", None, &[("Bad Key".to_string(), "v".to_string())]).is_err());
    }

    #[test]
    fn paths_and_names() {
        assert_eq!(join("/var/log", "syslog"), "/var/log/syslog");
        assert_eq!(join("/", "etc"), "/etc");
        assert_eq!(base_name("/var/log/"), "log");
        assert_eq!(base_name("a.txt"), "a.txt");
        assert_eq!(numbered("dump.sql", 2), "dump 2.sql");
        assert_eq!(numbered("dump.tar.gz", 3), "dump.tar 3.gz");
        assert_eq!(numbered(".bashrc", 2), ".bashrc 2");
        assert_eq!(numbered("Makefile", 2), "Makefile 2");
    }

    #[test]
    fn a_part_has_a_name_of_its_own() {
        let p = part_name("dump.sql");
        assert!(p.starts_with("dump.sql.") && p.ends_with(".kairo-part"), "{p}");
        assert_ne!(p, part_name("dump.sql"));
        assert!(remote_part("/srv/a b").starts_with("/srv/.a b.") && remote_part("/x").starts_with("/.x."));
        assert!(part_name(&"ü".repeat(127)).len() < 254);
    }

    #[tokio::test]
    async fn a_download_gets_its_name_when_it_is_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let names = || {
            let mut n: Vec<String> = std::fs::read_dir(tmp.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            n.sort();
            n
        };
        let to = tmp.path().join("a.txt");
        let mut l = Landing::open(&to).await.unwrap();
        l.file.write_all(b"new").await.unwrap();
        assert!(!to.exists() && names().len() == 1);
        drop(l);
        assert!(names().is_empty(), "given up: nothing stays");
        // The name was taken while it came: both are kept.
        let mut l = Landing::open(&to).await.unwrap();
        l.file.write_all(b"new").await.unwrap();
        std::fs::write(&to, "another").unwrap();
        assert_eq!(l.land(false).await.unwrap(), tmp.path().join("a 2.txt"));
        assert_eq!(names(), ["a 2.txt", "a.txt"]);
        assert_eq!((std::fs::read(&to).unwrap(), std::fs::read(tmp.path().join("a 2.txt")).unwrap()), (b"another".to_vec(), b"new".to_vec()));
        let mut l = Landing::open(&to).await.unwrap();
        l.file.write_all(b"over").await.unwrap();
        assert_eq!(l.land(true).await.unwrap(), to);
        assert_eq!((names().len(), std::fs::read(&to).unwrap()), (2, b"over".to_vec()));
    }

    /// While a private file is replaced, the new one is as private from its first byte.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_download_over_a_private_file_is_private_on_its_way() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let to = tmp.path().join("keys.txt");
        std::fs::write(&to, "old").unwrap();
        std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let mut l = Landing::open(&to).await.unwrap();
        l.file.write_all(b"new").await.unwrap();
        assert_eq!(mode(&l.part), 0o600, "on its way");
        l.land(true).await.unwrap();
        assert_eq!((mode(&to), std::fs::read(&to).unwrap()), (0o600, b"new".to_vec()));
        // One that may only be read keeps that too, and can still be written on its way.
        std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o400)).unwrap();
        let mut l = Landing::open(&to).await.unwrap();
        l.file.write_all(b"newer").await.unwrap();
        l.land(true).await.unwrap();
        assert_eq!((mode(&to), std::fs::read(&to).unwrap()), (0o400, b"newer".to_vec()));
    }

    #[test]
    fn a_local_target_that_exists_is_a_choice() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.txt"), "x").unwrap();
        std::fs::write(tmp.path().join("a 2.txt"), "x").unwrap();
        assert_eq!(local_target(tmp.path(), "a.txt", Exists::Ask), Err(Failure::Exists("a.txt".into())));
        assert_eq!(local_target(tmp.path(), "a.txt", Exists::Keep).unwrap(), Some(tmp.path().join("a 3.txt")));
        assert_eq!(local_target(tmp.path(), "a.txt", Exists::Skip).unwrap(), None);
        assert_eq!(local_target(tmp.path(), "a.txt", Exists::Replace).unwrap(), Some(tmp.path().join("a.txt")));
        assert_eq!(local_target(tmp.path(), "new.txt", Exists::Ask).unwrap(), Some(tmp.path().join("new.txt")));
    }
}
