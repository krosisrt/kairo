//! Login prompts answered by skein (DESIGN §8). For a host with a stored secret, or with
//! `prompts = "dialog"`, `ssh` starts with `SSH_ASKPASS=<skein's binary>` and
//! `SSH_ASKPASS_REQUIRE=force`; ssh then runs skein's binary for each prompt.
//!
//! - That run is the **helper** ([`helper_main`]): it passes the prompt to the running app over
//!   a Unix socket and prints the answer for ssh.
//! - The app runs the **server** ([`Server`]): a socket in a private folder (700; the socket
//!   600), and a random token per session, so only that session's ssh gets that session's
//!   answers.
//!
//! The request is three lines and the prompt: the token, ssh's `SSH_ASKPASS_PROMPT` ("confirm",
//! "none" or empty), then the prompt text to the end. The answer is `1\n<text>` or `0\n` (no
//! answer: the helper exits 1 and ssh gives up on that prompt).

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub const ENV_SOCKET: &str = "SKEIN_ASKPASS_SOCKET";
pub const ENV_TOKEN: &str = "SKEIN_ASKPASS_TOKEN";

/// The longest prompt accepted.
const MAX_PROMPT: usize = 8192;

/// What a prompt asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// "Are you sure you want to continue connecting (yes/no/[fingerprint])?": always the
    /// user's to answer, never from the keychain.
    HostKey,
    /// ssh's `SSH_ASKPASS_PROMPT=confirm` (a FIDO touch, an agent confirmation): yes or no.
    Confirm,
    /// `SSH_ASKPASS_PROMPT=none`: a message only, nothing to answer.
    Notice,
    /// "user@host's password:".
    Password,
    /// "Enter passphrase for key '…':".
    Passphrase,
    /// Anything else: a one-time code, keyboard-interactive.
    Other,
}

pub fn classify(prompt: &str, prompt_env: &str) -> Kind {
    let p = prompt.to_ascii_lowercase();
    if prompt_env == "confirm" {
        return Kind::Confirm;
    }
    if prompt_env == "none" {
        return Kind::Notice;
    }
    if p.contains("(yes/no") || p.contains("continue connecting") {
        Kind::HostKey
    } else if p.contains("passphrase for") {
        Kind::Passphrase
    } else if p.trim_end().ends_with("password:") || p.contains("password for") {
        Kind::Password
    } else {
        Kind::Other
    }
}

/// Where a prompt's answer comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The host's stored secret.
    Keychain,
    /// skein's dialog (the user).
    Dialog,
    /// Nothing to answer (a notice).
    Nothing,
}

/// Whether the host's stored secret may answer this prompt. A jump host on the way asks through the
/// same ssh, and a server words its own questions, so a prompt counts only when ssh itself says
/// whose it is: a key file's passphrase, `account`'s password, or a server's question that ssh has
/// marked with `account`. `account` is the host's own (`Effective::login_account`).
pub fn is_the_hosts(prompt: &str, kind: Kind, account: Option<&str>) -> bool {
    let p = prompt.trim();
    if p.contains('\n') {
        return false;
    }
    if kind == Kind::Passphrase && p.starts_with("Enter passphrase for key '") {
        return true;
    }
    let Some((user, host)) = account.and_then(|a| a.rsplit_once('@')) else { return false };
    let same = |said: &str, user: &str, host: &str| said.rsplit_once('@').is_some_and(|(u, h)| u == user && h.eq_ignore_ascii_case(host));
    if let Some(rest) = p.strip_prefix('(') {
        return kind == Kind::Password && rest.split_once(") ").is_some_and(|(said, _)| same(said, user, host));
    }
    // ssh cuts long names here: `%.30s@%.128s's password: `.
    let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    kind == Kind::Password && p.strip_suffix("'s password:").is_some_and(|said| same(said, &cut(user, 30), &cut(host, 128)))
}

/// The keychain name under which a host's login is remembered. A passphrase has a prefix of its own,
/// so that it is never sent to a server as a password.
pub fn secret_name(alias: &str, kind: Kind) -> String {
    let clean: String = alias.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@') { c } else { '-' }).collect();
    format!("{}{clean}", if kind == Kind::Passphrase { KEY_PREFIX } else { "login-" })
}

const KEY_PREFIX: &str = "key-";

/// Whether the secret of this name may answer such a prompt (one remembered before there were two
/// prefixes may be either).
pub fn suits(name: &str, kind: Kind) -> bool {
    !(kind == Kind::Password && name.starts_with(KEY_PREFIX))
}

/// The kept secret that answers this prompt of the host's own; None when there is none. A host names
/// one secret (`login_secret`); its key's passphrase can be kept beside a password: `passphrase`, the name it
/// has for that.
pub fn kept_as(passphrase: Option<&str>, named: Option<&str>, kind: Kind, kept: impl Fn(&str) -> bool) -> Option<String> {
    if kind == Kind::Passphrase && !named.is_some_and(|n| n.starts_with(KEY_PREFIX)) {
        if let Some(own) = passphrase.filter(|n| kept(n)) {
            return Some(own.to_string());
        }
    }
    named.filter(|n| suits(n, kind)).map(str::to_string)
}

/// The name to remember an answer under. A passphrase never takes the place of what the host names
/// (its password, or one that several hosts share).
pub fn remember_as(alias: &str, named: Option<&str>, kind: Kind) -> String {
    match named {
        Some(n) if kind != Kind::Passphrase || n.starts_with(KEY_PREFIX) => n.to_string(),
        _ => secret_name(alias, kind),
    }
}

/// `name`, or with a number after it when another host's login is kept under it: a renamed host still names
/// what it had, and two names can be written alike (`a:b`, `a-b`). One password would go to both servers.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut free = name.to_string();
    let mut n = 1;
    while taken(&free) {
        n += 1;
        free = format!("{name}-{n}");
    }
    free
}

/// The rule (DESIGN §8): a password or passphrase prompt is answered from the keychain once per
/// connection when the host has a stored secret for it (`has_secret`: with [`is_the_hosts`] and
/// [`suits`]; `used`: it was sent already, so a second prompt means it was wrong); host keys,
/// confirmations and anything else always go to the user.
pub fn source(kind: Kind, has_secret: bool, used: bool) -> Source {
    match kind {
        Kind::Notice => Source::Nothing,
        Kind::Password | Kind::Passphrase if has_secret && !used => Source::Keychain,
        _ => Source::Dialog,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub token: String,
    pub prompt: String,
    pub kind: Kind,
}

/// Answers a request: `Some(text)` to answer, `None` to give no answer. It may block (a dialog).
pub type Handler = Arc<dyn Fn(Request) -> Option<String> + Send + Sync>;

pub struct Server {
    pub socket: PathBuf,
    dir: PathBuf,
}

impl Server {
    /// Binds a socket in a new private folder under `parent` and answers each connection on
    /// its own thread.
    pub fn start(parent: &Path, handler: Handler) -> std::io::Result<Server> {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let dir = parent.join(format!("skein-{}-{}", std::process::id(), token()?.get(..8).unwrap_or("0")));
        std::fs::DirBuilder::new().mode(0o700).recursive(true).create(&dir)?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        let socket = dir.join("askpass.sock");
        let listener = UnixListener::bind(&socket)?;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
        std::thread::Builder::new().name("askpass".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let handler = handler.clone();
                let _ = std::thread::Builder::new().name("askpass-conn".into()).spawn(move || {
                    let _ = serve(stream, &handler);
                });
            }
        })?;
        Ok(Server { socket, dir })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_dir(&self.dir);
    }
}

fn serve(stream: UnixStream, handler: &Handler) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut token = String::new();
    let mut prompt_env = String::new();
    reader.read_line(&mut token)?;
    reader.read_line(&mut prompt_env)?;
    let mut prompt = String::new();
    reader.take(MAX_PROMPT as u64).read_to_string(&mut prompt)?;
    let token = token.trim_end().to_string();
    let kind = classify(&prompt, prompt_env.trim_end());
    let answer = handler(Request { token, prompt, kind });
    let mut out = stream;
    match answer {
        Some(a) => write!(out, "1\n{a}")?,
        None => writeln!(out, "0")?,
    }
    out.flush()
}

/// The helper's side: asks the app; `Ok(None)` when it gave no answer.
pub fn ask(socket: &Path, token: &str, prompt_env: &str, prompt: &str) -> std::io::Result<Option<String>> {
    let mut s = UnixStream::connect(socket)?;
    write!(s, "{token}\n{prompt_env}\n{prompt}")?;
    s.shutdown(std::net::Shutdown::Write)?;
    let mut reply = String::new();
    s.read_to_string(&mut reply)?;
    Ok(reply.strip_prefix("1\n").map(str::to_string))
}

/// skein's binary run by ssh as `SSH_ASKPASS`: returns the exit code, or `None` when this is a
/// normal start (the app then runs). Prints the answer for ssh on stdout.
pub fn helper_main() -> Option<i32> {
    let socket = std::env::var_os(ENV_SOCKET)?;
    let token = std::env::var(ENV_TOKEN).ok()?;
    let prompt = std::env::args().nth(1).unwrap_or_default();
    let prompt_env = std::env::var("SSH_ASKPASS_PROMPT").unwrap_or_default();
    match ask(Path::new(&socket), &token, &prompt_env, &prompt) {
        Ok(Some(answer)) => {
            if prompt_env != "confirm" && prompt_env != "none" {
                println!("{answer}");
            }
            Some(0)
        }
        Ok(None) => Some(1),
        Err(e) => {
            eprintln!("skein askpass: {e}");
            Some(1)
        }
    }
}

/// 32 random bytes as hex: a session's token.
pub fn token() -> std::io::Result<String> {
    let mut b = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// The folder for the socket: `$XDG_RUNTIME_DIR` (per user, 700), else the temporary folder
/// (on macOS a per-user folder).
pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(std::env::temp_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;

    /// Fault 62: a passphrase took the place of the password kept for the host.
    #[test]
    fn a_passphrase_is_kept_beside_the_password() {
        let none = |_: &str| false;
        let with_key = |n: &str| n == "key-web1";
        assert_eq!(remember_as("web1", Some("login-web1"), Kind::Passphrase), "key-web1");
        assert_eq!(remember_as("web1", Some("shared"), Kind::Passphrase), "key-web1");
        assert_eq!(remember_as("web1", Some("key-other"), Kind::Passphrase), "key-other");
        assert_eq!(remember_as("web1", Some("shared"), Kind::Password), "shared");
        assert_eq!(remember_as("web1", None, Kind::Password), "login-web1");
        assert_eq!(kept_as(Some("key-web1"), Some("login-web1"), Kind::Passphrase, with_key).as_deref(), Some("key-web1"));
        assert_eq!(kept_as(Some("key-web1"), Some("login-web1"), Kind::Password, with_key).as_deref(), Some("login-web1"));
        // One remembered before there were two names may be a passphrase.
        assert_eq!(kept_as(Some("key-web1"), Some("login-web1"), Kind::Passphrase, none).as_deref(), Some("login-web1"));
        // A new host of a name that had one.
        assert_eq!(kept_as(None, Some("login-web1"), Kind::Passphrase, with_key).as_deref(), Some("login-web1"));
        assert_eq!(kept_as(Some("key-web1"), Some("key-web1"), Kind::Password, with_key), None);
        assert_eq!(kept_as(Some("key-web1"), None, Kind::Password, none), None);
    }

    #[test]
    fn a_new_host_of_a_renamed_ones_name_keeps_its_password_apart() {
        let s = crate::settings::Settings::parse("[host.shop]\nlogin_secret = \"login-web\"\n[group.lab]\nlogin_secret = \"login-web-2\"\n[host.nas]\nlogin_secret = \"login-nas\"\n").unwrap();
        let name = |alias: &str| free_name(&remember_as(alias, None, Kind::Password), |n| s.names_login_elsewhere(alias, n));
        assert_eq!((name("web").as_str(), name("nas").as_str(), name("new").as_str()), ("login-web-3", "login-nas", "login-new"));
        assert_eq!(name("a:b"), "login-a-b");
    }

    #[test]
    fn prompts_are_classified() {
        assert_eq!(classify("ops@db-1's password: ", ""), Kind::Password);
        assert_eq!(classify("Enter passphrase for key '/home/u/.ssh/id_ed25519': ", ""), Kind::Passphrase);
        assert_eq!(
            classify("The authenticity of host 'x' can't be established.\nAre you sure you want to continue connecting (yes/no/[fingerprint])? ", ""),
            Kind::HostKey
        );
        assert_eq!(classify("Verification code: ", ""), Kind::Other);
        assert_eq!(classify("Confirm user presence for key", "confirm"), Kind::Confirm);
        assert_eq!(classify("Touch your key", "none"), Kind::Notice);
    }

    #[test]
    fn where_answers_come_from() {
        assert_eq!(source(Kind::Password, true, false), Source::Keychain);
        assert_eq!(source(Kind::Passphrase, true, false), Source::Keychain);
        assert_eq!(source(Kind::Password, true, true), Source::Dialog, "a second prompt: the stored one was wrong");
        assert_eq!(source(Kind::Password, false, false), Source::Dialog);
        assert_eq!(source(Kind::HostKey, true, false), Source::Dialog, "host keys are never answered alone");
        assert_eq!(source(Kind::Other, true, false), Source::Dialog);
        assert_eq!(source(Kind::Confirm, true, false), Source::Dialog);
        assert_eq!(source(Kind::Notice, true, false), Source::Nothing);
    }

    #[test]
    fn a_stored_secret_is_only_for_its_own_host() {
        let ours = |p: &str| is_the_hosts(p, classify(p, ""), Some("ops@db-1.lan"));
        assert!(ours("ops@db-1.lan's password: "));
        assert!(ours("(ops@DB-1.lan) Password: "), "PAM, as ssh 8.9 and later mark it");
        assert!(ours("Enter passphrase for key '/home/u/.ssh/id_ed25519': "));
        // The jump host, first on the way.
        assert!(!ours("ops@bastion's password: "));
        assert!(!ours("(ops@bastion) Password: "));
        // A server that words its question as ours.
        assert!(!ours("(ops@bastion) ops@db-1.lan's password: "));
        assert!(!ours("(ops@bastion) Enter passphrase for key '/home/u/.ssh/id_ed25519': "));
        assert!(!ours("Password: "), "nobody says whose");
        assert!(!ours("Enter ops@db-1.lan's new password: "));
        assert!(!ours("root@db-1.lan's password: "));
        assert!(!is_the_hosts("ops@db-1.lan's password: ", Kind::Password, None));
        let long = "u".repeat(40);
        assert!(is_the_hosts(&format!("{}@h's password: ", "u".repeat(30)), Kind::Password, Some(&format!("{long}@h"))));
    }

    #[test]
    fn a_passphrase_is_never_a_password() {
        assert_eq!(secret_name("prod-db-1", Kind::Password), "login-prod-db-1");
        assert_eq!(secret_name("odd name/x", Kind::Passphrase), "key-odd-name-x");
        assert!(crate::macros::is_secret_name(&secret_name("odd name/x", Kind::Passphrase)));
        assert!(!suits("key-web", Kind::Password) && suits("key-web", Kind::Passphrase));
        assert!(suits("login-web", Kind::Password) && suits("login-web", Kind::Passphrase));
    }

    #[test]
    fn round_trip_through_the_socket() {
        let tmp = tempfile::tempdir().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = seen.clone();
        let server = Server::start(
            tmp.path(),
            Arc::new(move |r: Request| {
                s2.lock().unwrap().push(r.clone());
                (r.token == "good").then(|| "hunter2".to_string())
            }),
        )
        .unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&server.socket), 0o600);
        assert_eq!(mode(server.socket.parent().unwrap()), 0o700);

        let prompt = "ops@db-1's password: ";
        assert_eq!(ask(&server.socket, "good", "", prompt).unwrap().as_deref(), Some("hunter2"));
        assert_eq!(ask(&server.socket, "bad", "", prompt).unwrap(), None);
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], Request { token: "good".into(), prompt: prompt.into(), kind: Kind::Password });

        let socket = server.socket.clone();
        drop(server);
        assert!(!socket.exists());
    }

    #[test]
    fn tokens_are_random_hex() {
        let (a, b) = (token().unwrap(), token().unwrap());
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
