//! Terminal lifecycle of the settings popup.
#[path = "support/terminal.rs"]
mod terminal;
use rustix::{
    process::{Pid, Signal, kill_process},
    termios::tcgetattr,
};
use std::{fs::File, io::Write, path::Path, time::Duration};
use subprocess::Exec;
use terminal::{Popup, Screen, picture, restored, terminal};
const LIMIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
enum Action {
    Save,
    Hangup,
    Send(Signal),
}

fn launch(home: &Path, slave: &File) -> Popup {
    launch_with(home, slave, &[])
}

fn launch_with(home: &Path, slave: &File, vars: &[(&str, &str)]) -> Popup {
    Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(["popup", "settings"])
            .env_clear()
            .env("HOME", home)
            .env("TERM", "xterm-256color")
            .env_extend(vars.iter().copied())
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}

fn assert_saved(output: &str) {
    let cursor = regex::Regex::new(r"\x1b\[\d+;\d+H").unwrap();
    let text = cursor.replace_all(output, " ");
    assert!(text.contains("Saved status line"));
}

fn exercise(action: Action, home: &Path) {
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    master.write_all(b"q").unwrap();
    let child = launch(home, &slave);
    let first = picture(&mut master, b"\x1b[?2026l");
    assert!(first.contains("Sidebar"));
    match action {
        Action::Save => master
            .write_all(b"\x1b[B\x1b[B\x1b[B\x1b[B\t a\x1b")
            .unwrap(),
        Action::Send(sig) => kill_process(
            Pid::from_raw(child.0.pid().try_into().unwrap()).unwrap(),
            sig,
        )
        .unwrap(),
        Action::Hangup => {
            drop(master);
            assert_eq!(
                child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
                Some(143)
            );
            return;
        }
    }
    assert_exit(action, &mut master, &child);
    restored(&slave, &before);
}

fn assert_exit(action: Action, master: &mut File, child: &Popup) {
    let last = picture(master, b"\x1b[?1049l");
    let expected = if matches!(action, Action::Save) {
        assert_saved(&last);
        0
    } else {
        143
    };
    assert_eq!(
        child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
        Some(expected)
    );
}

#[test]
fn terminal_restoration_and_pane_loss() {
    let home = tempfile::tempdir().unwrap();
    for action in [
        Action::Send(Signal::TERM),
        Action::Send(Signal::HUP),
        Action::Hangup,
        Action::Save,
    ] {
        exercise(action, home.path());
    }
    let config = std::fs::read_to_string(home.path().join(".orch/settings.toml")).unwrap();
    assert!(config.contains("blocks = [\"context\", \"repo\""));
}

#[test]
fn named_doctor_page_receives_background_checks() {
    let home = tempfile::tempdir().unwrap();
    let (mut master, slave) = terminal();
    let child = Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(["popup", "settings", "--tab", "Doctor"])
            .env_clear()
            .env("HOME", home.path())
            .env("PATH", "/usr/bin:/bin")
            .env("TERM", "xterm-256color")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave)
            .start()
            .unwrap(),
    );
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "Problems");
    screen.wait_for(&mut master, "Enter fix");
    screen.wait_for(&mut master, "f fix all");
    master.write_all(b"\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert_eq!(
        child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
        Some(0)
    );
}

#[path = "popup/preview.rs"]
mod preview;

#[path = "popup/appearance.rs"]
mod appearance;

#[path = "popup/demo_session.rs"]
mod demo_session;

#[test]
fn sidebar_reports_a_missing_socket() {
    let home = tempfile::tempdir().unwrap();
    let socket = home.path().join("missing");
    let (mut master, slave) = terminal();
    let child = launch_with(
        home.path(),
        &slave,
        &[("HERDR_SOCKET_PATH", socket.to_str().unwrap())],
    );
    let frame = picture(&mut master, b"\x1b[?2026l");
    master.write_all(b"\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert!(child.0.wait_timeout(LIMIT).unwrap().unwrap().success());
    assert!(frame.contains("Herdr is not running."), "{frame}");
}
