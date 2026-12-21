//! Herdr actions share the live view's per-socket registration.
#[path = "support/terminal.rs"]
mod terminal;
use rustix::termios::tcgetattr;
use std::{
    fs, io::Write, os::unix::fs::PermissionsExt, path::Path, process::Command, time::Duration,
};
use subprocess::Exec;
use terminal::{Popup, picture, restored, terminal};

fn action(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("HERDR_SOCKET_PATH", "test")
        .args(["usage", "--open-popup"]);
    cmd
}

fn fake_herdr(home: &Path) {
    let path = home.join("herdr");
    fs::write(
        &path,
        r#"#!/bin/sh
if [ "$1" = plugin ]; then
    echo "$*" >> "$HOME/opens"
    echo "${9#*=}" > "$HOME/token"
fi
echo '{}'
"#,
    )
    .unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

fn token(home: &Path) -> String {
    for _ in 0..200 {
        let text = fs::read_to_string(home.join("token")).unwrap_or_default();
        if text.trim().len() == 32 {
            return text.trim().to_string();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("missing registration token")
}

#[test]
fn action_waits_for_the_first_frame_and_keeps_an_existing_usage_view() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fake_herdr(home);
    let mut opener = action(home).spawn().unwrap();
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    let child = launch(home, &slave);
    picture(&mut master, b"\x1b[?2026l");
    assert!(opener.wait().unwrap().success());
    assert!(action(home).status().unwrap().success());
    let opens = fs::read_to_string(home.join("opens")).unwrap();
    assert_eq!(opens.lines().count(), 1);
    assert!(
        opens.contains("--plugin combinaut.usage --entrypoint view --env ORCH_USAGE_POPUP_TOKEN=")
    );
    master.write_all(b"q").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert!(
        child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap()
            .success()
    );
    restored(&slave, &before);
}

fn launch(home: &Path, slave: &fs::File) -> Popup {
    Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(["usage", "--popup"])
            .env_clear()
            .env("HOME", home)
            .env("PATH", home)
            .env("HERDR_SOCKET_PATH", "test")
            .env("ORCH_USAGE_POPUP_TOKEN", token(home))
            .env("TERM", "xterm-256color")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}
