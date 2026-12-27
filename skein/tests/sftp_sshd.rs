//! End to end: SFTP over the system ssh's sftp subsystem (SKEIN-24, docs/sftp/PLAN.md) against
//! the CI's sshd (`SKEIN_TEST_SSHD=host:port:user:password`, as the askpass and tunnel tests).
//! It proves the plan's transport: `ssh -s <host> sftp` with Skein's askpass, russh-sftp's client
//! over its pipes; then every step the Files panel uses.

use skein::askpass::{Kind, Request, Server};
use skein::sftp::{Exists, Failure, Osc7Setup, Remote, OSC7_MARK};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

struct Sshd {
    host: String,
    port: String,
    user: String,
    password: String,
}

fn sshd() -> Option<Sshd> {
    let Ok(v) = std::env::var("SKEIN_TEST_SSHD") else {
        assert!(std::env::var_os("SKEIN_REQUIRE_SSHD").is_none(), "SKEIN_REQUIRE_SSHD is set but SKEIN_TEST_SSHD is not");
        return None;
    };
    let mut p = v.splitn(4, ':').map(str::to_string);
    Some(Sshd { host: p.next()?, port: p.next()?, user: p.next()?, password: p.next()? })
}

fn config(s: &Sshd, dir: &std::path::Path) -> std::path::PathBuf {
    let c = dir.join("ssh_config");
    std::fs::write(
        &c,
        format!(
            "Host sftptest\n  HostName {}\n  Port {}\n  User {}\n  StrictHostKeyChecking no\n  UserKnownHostsFile {}\n  \
             PreferredAuthentications password\n  PubkeyAuthentication no\n  NumberOfPasswordPrompts 1\n",
            s.host,
            s.port,
            s.user,
            dir.join("known_hosts").display()
        ),
    )
    .unwrap();
    c
}

fn askpass(dir: &std::path::Path, answer: String) -> (Server, Vec<(String, String)>) {
    let server = Server::start(dir, Arc::new(move |r: Request| (r.kind == Kind::Password).then(|| answer.clone()))).unwrap();
    let env = vec![
        ("SSH_ASKPASS".to_string(), env!("CARGO_BIN_EXE_skein-askpass").to_string()),
        ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
        ("DISPLAY".into(), ":0".into()),
        (skein::askpass::ENV_SOCKET.into(), server.socket.display().to_string()),
        (skein::askpass::ENV_TOKEN.into(), "t0ken".into()),
    ];
    (server, env)
}

/// One at a time: some tests stop or end every sftp-server of the account.
static ALONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A signal to the sftp servers the tests' sshd has started (Linux: the CI).
fn signal_servers(signal: i32) {
    let mut hit = 0;
    for e in std::fs::read_dir("/proc").unwrap().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
        if std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == "sftp-server") {
            // SAFETY: a plain signal to a process found just now.
            unsafe { libc::kill(pid, signal) };
            hit += 1;
        }
    }
    assert!(hit > 0, "no sftp-server is running");
}

/// What is in a folder of the host, hidden names too, on this machine's disk (the same one).
fn on_disk(dir: &str) -> Vec<String> {
    let mut n: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    n.sort();
    n
}

/// Faults 2 and 36: until an upload is whole, the file it replaces is as it was, and a new one is
/// not there under its name.
#[tokio::test(flavor = "multi_thread")]
async fn an_upload_that_does_not_end_changes_nothing() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let Some(s) = sshd() else {
        eprintln!("SKEIN_TEST_SSHD not set: skipped (CI sets it)");
        return;
    };
    let _alone = ALONE.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let cfg = config(&s, tmp.path());
    let (_server, env) = askpass(tmp.path(), s.password.clone());
    let r = Remote::connect("sftptest", Some(&cfg), &env).await.expect("sftp");
    let base = skein::sftp::join(&r.home().await.unwrap(), &format!("skein-kept-{}", std::process::id()));
    r.mkdir(&base).await.unwrap();
    let there = |n: &str| skein::sftp::join(&base, n);
    let none = AtomicBool::new(false);
    let quiet = |_: u64| {};
    let new = tmp.path().join("run.sh");
    std::fs::write(&new, vec![b'n'; 400_000]).unwrap();
    std::fs::write(tmp.path().join("old"), b"the old one").unwrap();
    let old = |name: &str| {
        let p = there(name);
        std::fs::copy(tmp.path().join("old"), &p).unwrap();
        let home = std::fs::metadata(&base).unwrap();
        std::os::unix::fs::chown(&p, Some(home.uid()), Some(home.gid())).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o750)).unwrap();
        p
    };
    let p = old("run.sh");

    // Stopped half way.
    let stop = AtomicBool::new(false);
    let cut = r.upload(&new, &base, Exists::Replace, &|n| stop.store(n > 0, Ordering::Relaxed), &stop).await;
    assert_eq!(cut, Err(Failure::Stopped));
    assert_eq!(std::fs::read(&p).expect("stopped: the old file is there"), b"the old one");
    assert_eq!(on_disk(&base), ["run.sh"]);

    // Replaced: the new text, the old one's mode, nothing beside it.
    r.upload(&new, &base, Exists::Replace, &quiet, &none).await.unwrap();
    assert_eq!(std::fs::read(&p).unwrap().len(), 400_000);
    assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o7777, 0o750, "its mode is kept");
    assert_eq!(on_disk(&base), ["run.sh"]);

    // Through a link: the file it leads to, and the link stays one.
    old("real.sh");
    std::fs::remove_file(&p).unwrap();
    std::os::unix::fs::symlink("real.sh", &p).unwrap();
    r.upload(&new, &base, Exists::Replace, &quiet, &none).await.unwrap();
    assert!(std::fs::symlink_metadata(&p).unwrap().is_symlink(), "the link stays");
    assert_eq!(std::fs::read(there("real.sh")).unwrap().len(), 400_000);
    std::fs::remove_file(&p).unwrap();
    std::fs::remove_file(there("real.sh")).unwrap();

    // Another account's file that may be written: it stays theirs.
    let p = old("run.sh");
    std::os::unix::fs::chown(&p, Some(0), None).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o666)).unwrap();
    r.upload(&new, &base, Exists::Replace, &quiet, &none).await.unwrap();
    assert_eq!((std::fs::metadata(&p).unwrap().uid(), std::fs::read(&p).unwrap().len()), (0, 400_000));

    // A folder where a file would go is not touched.
    std::fs::remove_file(&p).unwrap();
    std::fs::create_dir(&p).unwrap();
    assert!(r.upload(&new, &base, Exists::Replace, &quiet, &none).await.is_err());
    assert!(std::fs::metadata(&p).unwrap().is_dir());
    std::fs::remove_dir(&p).unwrap();

    // Once for each upload: more progress may be told after the server is gone.
    let ended = AtomicBool::new(false);
    let lost = |n: u64| {
        if n >= 200_000 && !ended.swap(true, Ordering::Relaxed) {
            signal_servers(libc::SIGKILL);
        }
    };
    // The connection lost half way: the old file as it was; a new one not there.
    let p = old("run.sh");
    let cut = r.upload(&new, &base, Exists::Replace, &lost, &none).await;
    assert!(cut.is_err(), "{cut:?}");
    assert_eq!(std::fs::read(&p).unwrap(), b"the old one");
    r.close().await;
    let r = Remote::connect("sftptest", Some(&cfg), &env).await.expect("sftp again");
    std::fs::rename(&new, tmp.path().join("fresh.sh")).unwrap();
    ended.store(false, Ordering::Relaxed);
    let cut = r.upload(&tmp.path().join("fresh.sh"), &base, Exists::Keep, &lost, &none).await;
    assert!(cut.is_err(), "{cut:?}");
    assert!(!std::path::Path::new(&there("fresh.sh")).exists(), "no half file under the full name");
    r.close().await;
    std::fs::remove_dir_all(&base).unwrap();
}

/// Fault 32: a server that does not answer whether a name is taken has not said that it is free.
#[tokio::test(flavor = "multi_thread")]
async fn no_answer_is_not_a_free_name() {
    let Some(s) = sshd() else {
        eprintln!("SKEIN_TEST_SSHD not set: skipped (CI sets it)");
        return;
    };
    let _alone = ALONE.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let cfg = config(&s, tmp.path());
    let (_server, env) = askpass(tmp.path(), s.password.clone());
    let r = Remote::connect("sftptest", Some(&cfg), &env).await.expect("sftp");
    let home = r.home().await.unwrap();
    let theirs = skein::sftp::join(&home, "answer.txt");
    let mine = tmp.path().join("answer.txt");
    std::fs::write(&mine, b"mine").unwrap();
    r.upload(&mine, &home, Exists::Keep, &|_| {}, &AtomicBool::new(false)).await.unwrap();
    std::fs::write(&mine, b"another").unwrap();
    signal_servers(libc::SIGSTOP);
    let wakes = std::thread::spawn(|| {
        // Longer than a request may take (30 s), shorter than two.
        std::thread::sleep(std::time::Duration::from_secs(34));
        signal_servers(libc::SIGCONT);
    });
    let sent = r.upload(&mine, &home, Exists::Keep, &|_| {}, &AtomicBool::new(false)).await;
    wakes.join().unwrap();
    assert_eq!(std::fs::read(&theirs).unwrap(), b"mine", "not written over: {sent:?}");
    assert!(sent.is_err(), "{sent:?}");
    r.close().await;
    std::fs::remove_file(&theirs).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn files_over_the_sftp_subsystem() {
    let Some(s) = sshd() else {
        eprintln!("SKEIN_TEST_SSHD not set: skipped (CI sets it)");
        return;
    };
    let _alone = ALONE.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let cfg = config(&s, tmp.path());
    let (_server, env) = askpass(tmp.path(), s.password.clone());
    let r = Remote::connect("sftptest", Some(&cfg), &env).await.expect("the session opens over ssh -s");
    let none = AtomicBool::new(false);
    let quiet = |_: u64| {};

    let home = r.home().await.unwrap();
    assert!(home.starts_with('/'), "{home}");
    let base = skein::sftp::join(&home, &format!("skein-sftp-{}", std::process::id()));
    r.mkdir(&base).await.unwrap();

    // Upload a file and a folder.
    let local = tmp.path().join("up");
    std::fs::create_dir_all(local.join("sub")).unwrap();
    std::fs::write(local.join("a.txt"), b"hello").unwrap();
    std::fs::write(local.join("sub").join("b.bin"), vec![7u8; 200_000]).unwrap();
    let sent = AtomicU64::new(0);
    let file = r.upload(&local.join("a.txt"), &base, Exists::Ask, &|n| sent.store(n, Ordering::Relaxed), &none).await.unwrap();
    assert_eq!(file.as_deref(), Some(skein::sftp::join(&base, "a.txt").as_str()));
    assert_eq!(sent.load(Ordering::Relaxed), 5);
    r.upload(&local, &base, Exists::Ask, &quiet, &none).await.unwrap();

    // The listing: folders first, then by name.
    let names: Vec<(String, bool)> = r.list(&base).await.unwrap().into_iter().map(|e| (e.name, e.dir)).collect();
    assert_eq!(names, [("up".to_string(), true), ("a.txt".to_string(), false)]);
    assert_eq!(r.size_of(&skein::sftp::join(&base, "up")).await.unwrap(), 200_005);

    // A target that exists: asked, kept both, or skipped.
    let again = r.upload(&local.join("a.txt"), &base, Exists::Ask, &quiet, &none).await;
    assert_eq!(again, Err(Failure::Exists("a.txt".into())));
    let kept = r.upload(&local.join("a.txt"), &base, Exists::Keep, &quiet, &none).await.unwrap();
    assert_eq!(kept.as_deref(), Some(skein::sftp::join(&base, "a 2.txt").as_str()));
    assert_eq!(r.upload(&local.join("a.txt"), &base, Exists::Skip, &quiet, &none).await.unwrap(), None);

    // Download the folder, whole.
    let down = tmp.path().join("down");
    std::fs::create_dir_all(&down).unwrap();
    let got = r.download(&skein::sftp::join(&base, "up"), &down, Exists::Keep, &quiet, &none).await.unwrap().unwrap();
    assert_eq!(std::fs::read(got.join("a.txt")).unwrap(), b"hello");
    assert_eq!(std::fs::read(got.join("sub").join("b.bin")).unwrap(), vec![7u8; 200_000]);
    let second = r.download(&skein::sftp::join(&base, "up"), &down, Exists::Keep, &quiet, &none).await.unwrap().unwrap();
    assert_eq!(second, down.join("up 2"));

    // Stopped mid-way: the partial file is gone.
    let stop = AtomicBool::new(false);
    let cut = r.upload(&local.join("sub").join("b.bin"), &base, Exists::Ask, &|n| stop.store(n > 0, Ordering::Relaxed), &stop).await;
    assert_eq!(cut, Err(Failure::Stopped));
    assert!(!r.exists(&skein::sftp::join(&base, "b.bin")).await.unwrap());

    // Rename (refused onto a name that exists), delete a folder with its contents.
    assert_eq!(r.rename(&skein::sftp::join(&base, "a 2.txt"), &skein::sftp::join(&base, "a.txt")).await, Err(Failure::Exists("a.txt".into())));
    r.rename(&skein::sftp::join(&base, "a 2.txt"), &skein::sftp::join(&base, "c.txt")).await.unwrap();
    r.remove(&base).await.unwrap();
    assert!(!r.exists(&base).await.unwrap());
    assert!(r.ended().is_none());
    r.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_says_why() {
    let Some(s) = sshd() else {
        eprintln!("SKEIN_TEST_SSHD not set: skipped (CI sets it)");
        return;
    };
    let _alone = ALONE.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let cfg = config(&s, tmp.path());
    let (_server, env) = askpass(tmp.path(), "wrong".into());
    let err = Remote::connect("sftptest", Some(&cfg), &env).await.err().expect("refused");
    assert!(err.to_lowercase().contains("permission denied"), "{err}");
}

/// SKEIN-37: the Files panel's "Set it up…" adds the OSC 7 lines to the account's ~/.bashrc once
/// (the CI's account logs in with bash, tests.yml), and an interactive bash then reports its
/// directory.
#[tokio::test(flavor = "multi_thread")]
async fn the_shell_is_set_up_to_report_its_directory() {
    let Some(s) = sshd() else {
        eprintln!("SKEIN_TEST_SSHD not set: skipped (CI sets it)");
        return;
    };
    let _alone = ALONE.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let cfg = config(&s, tmp.path());
    let (_server, env) = askpass(tmp.path(), s.password.clone());
    let r = Remote::connect("sftptest", Some(&cfg), &env).await.expect("sftp");
    let home = r.home().await.unwrap();
    let rc = format!("{home}/.bashrc");
    let before = if r.exists(&rc).await.unwrap() { r.read_text(&rc, 1 << 20).await.unwrap() } else { String::new() };

    assert_eq!(r.setup_osc7().await.unwrap(), Osc7Setup::Added { file: "~/.bashrc".into() });
    assert_eq!(r.setup_osc7().await.unwrap(), Osc7Setup::There { file: "~/.bashrc".into() }, "added once");
    let after = r.read_text(&rc, 1 << 20).await.unwrap();
    assert!(after.starts_with(&before), "the file's own lines are kept");
    assert_eq!(after.matches(OSC7_MARK).count(), 1);

    // A bash that reads it reports where it is.
    let out = std::process::Command::new("ssh")
        .args(["-F", &cfg.display().to_string(), "sftptest", "bash -ic 'cd /tmp && __skein_osc7' 2>/dev/null"])
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("\x1b]7;file://") && said.contains("/tmp\x1b\\"), "{said:?}");
    r.close().await;
}

/// A Skein-only host (SKEIN-40, docs/connections/PLAN.md): no block of its name, its fields
/// passed as `-o` options (`skein::connect`), the rest from the config's `Host *`.
#[tokio::test(flavor = "multi_thread")]
async fn a_skein_only_host_opens_with_its_fields_as_options() {
    let Some(s) = sshd() else {
        eprintln!("SKEIN_TEST_SSHD not set: skipped (CI sets it)");
        return;
    };
    let _alone = ALONE.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let cfg = tmp.path().join("ssh_config");
    std::fs::write(
        &cfg,
        format!(
            "Host *\n  StrictHostKeyChecking no\n  UserKnownHostsFile {}\n  PreferredAuthentications password\n  \
             PubkeyAuthentication no\n  NumberOfPasswordPrompts 1\n",
            tmp.path().join("known_hosts").display()
        ),
    )
    .unwrap();
    let store = skein::store::Store::memory();
    let new = skein::store::NewConnection {
        name: "skein-only-sftp".into(),
        ssh: skein::store::SshFields { host_name: Some(s.host.clone()), user: Some(s.user.clone()), port: s.port.parse().ok(), ..Default::default() },
        ..Default::default()
    };
    let c = store.insert(&new, skein::store::Owner::Skein, skein::store::LinkState::InStep, None, None).unwrap();
    let options = skein::connect::ssh_options(&c, &|n| store.by_name(n).unwrap());
    assert!(!options.is_empty());
    let (_server, env) = askpass(tmp.path(), s.password.clone());
    let r = Remote::connect_with("skein-only-sftp", Some(&cfg), &env, &options).await.expect("the session opens with the host's fields");
    assert!(r.home().await.unwrap().starts_with('/'));
    r.close().await;
}
