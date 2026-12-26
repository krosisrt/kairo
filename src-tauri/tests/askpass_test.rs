//! ssh runs the app's own program for a password or a question (`SSH_ASKPASS`): it must pass the
//! prompt to the running app and print the answer, and never start as the app.

use skein::askpass::{Kind, Server, ENV_SOCKET, ENV_TOKEN};
use std::process::Command;
use std::sync::Arc;

#[test]
fn the_app_answers_ssh() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(dir.path(), Arc::new(|r| (r.token == "good" && r.kind == Kind::Password).then(|| "hunter2".into()))).unwrap();
    let run = |token: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_oculus-gui"))
            .arg("ops@db-1's password: ")
            .env(ENV_SOCKET, &server.socket)
            .env(ENV_TOKEN, token)
            // Had it started as the app, it would have made its data folder here.
            .env("OCULUS_DATA_DIR", dir.path().join("data"))
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };
    assert_eq!(run("good"), (Some(0), "hunter2\n".into()));
    assert_eq!(run("bad"), (Some(1), String::new()));
    assert!(!dir.path().join("data").exists());
}
