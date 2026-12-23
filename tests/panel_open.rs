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
    master.write_all(b"\x1b").unwrap();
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

fn fake_legacy_herdr(home: &Path) {
    let fake = home.join("herdr");
    fs::write(
        &fake,
        r#"#!/bin/sh
if [ "$1" != plugin ]; then
    echo '{}'
    exit 0
fi
printf '%s\n' "$*" >> "$HOME/opens"
if [ "$8" = --env ]; then
    echo 'unknown --env'
    exit 1
fi
if [ "$#" -ne 7 ] || [ "$6" != --entrypoint ] || [ "$7" != view ]; then
    echo 'missing view entrypoint'
    exit 1
fi
: > "$HOME/retried"
echo '{}'
"#,
    )
    .unwrap();
    fs::set_permissions(fake, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn action_retries_without_token_and_keeps_the_view_entrypoint() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fake_legacy_herdr(home);
    let mut opener = action(home).spawn().unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !home.join("retried").exists() {
        assert!(
            opener.try_wait().unwrap().is_none(),
            "tokenless popup retry failed"
        );
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    let (mut master, slave) = terminal();
    let _popup = launch_with_token(home, &slave, None);
    picture(&mut master, b"\x1b[?2026l");
    assert!(opener.wait().unwrap().success());
    let attempts = fs::read_to_string(home.join("opens")).unwrap();
    let mut attempts = attempts.lines();
    assert!(
        attempts
            .next()
            .unwrap()
            .contains("--env ORCH_USAGE_POPUP_TOKEN=")
    );
    assert_eq!(
        attempts.next(),
        Some("plugin pane open --plugin combinaut.usage --entrypoint view")
    );
    assert_eq!(attempts.next(), None);
}

fn launch(home: &Path, slave: &fs::File) -> Popup {
    launch_with_token(home, slave, Some(token(home)))
}

fn launch_with_token(home: &Path, slave: &fs::File, token: Option<String>) -> Popup {
    let mut command = Exec::cmd(env!("CARGO_BIN_EXE_orch"))
        .args(["usage", "--popup"])
        .env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("HERDR_SOCKET_PATH", "test")
        .env("TERM", "xterm-256color")
        .stdin(slave.try_clone().unwrap())
        .stdout(slave.try_clone().unwrap());
    if let Some(token) = token {
        command = command.env("ORCH_USAGE_POPUP_TOKEN", token);
    }
    Popup(command.start().unwrap())
}
