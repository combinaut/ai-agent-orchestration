//! Terminal lifecycle of the settings popup.
#[path = "support/terminal.rs"]
mod terminal;
use rustix::{
    process::{Pid, Signal, kill_process},
    termios::tcgetattr,
};
use std::{fs::File, io::Write, path::Path, time::Duration};
use subprocess::Exec;
use terminal::{Popup, picture, restored, terminal};
const LIMIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
enum Action {
    Save,
    Hangup,
    Send(Signal),
}

fn launch(home: &Path, slave: &File) -> Popup {
    Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(["popup", "settings"])
            .env_clear()
            .env("HOME", home)
            .env("TERM", "xterm-256color")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}

fn exercise(action: Action, home: &Path) {
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    master.write_all(b"q").unwrap();
    let child = launch(home, &slave);
    let first = picture(&mut master, b"\x1b[?2026l");
    assert!(first.contains("Architect order"));
    match action {
        Action::Save => master.write_all(b"\x1b[C sq").unwrap(),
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
    let last = picture(&mut master, b"\x1b[?1049l");
    let expected = if matches!(action, Action::Save) {
        assert!(last.contains("Saved status"));
        0
    } else {
        143
    };
    assert_eq!(
        child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
        Some(expected)
    );
    restored(&slave, &before);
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
fn doctor_tab_receives_background_checks() {
    let home = tempfile::tempdir().unwrap();
    let (mut master, slave) = terminal();
    let child = Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(["popup", "settings"])
            .env_clear()
            .env("HOME", home.path())
            .env("PATH", "/usr/bin:/bin")
            .env("TERM", "xterm-256color")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave)
            .start()
            .unwrap(),
    );
    picture(&mut master, b"\x1b[?2026l");
    master.write_all(b"\x1b[C\x1b[C\x1b[C\x1b[C\x1b[C").unwrap();
    let checks = picture(&mut master, b"Watchers");
    assert!(checks.contains("Settings"));
    master.write_all(b"q").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert_eq!(
        child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
        Some(0)
    );
}

#[test]
fn settings_status_line_probes_style_on_each_visit() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".claude");
    std::fs::create_dir(&root).unwrap();
    let (mut master, slave) = terminal();
    let child = launch(home.path(), &slave);
    picture(&mut master, b"\x1b[?2026l");
    for style in ["brief", "detailed"] {
        std::fs::write(
            root.join("settings.json"),
            format!(r#"{{"outputStyle":"{style}"}}"#),
        )
        .unwrap();
        master.write_all(b"\x1b[C").unwrap();
        picture(&mut master, style.as_bytes());
        master.write_all(b"\x1b[D").unwrap();
        picture(&mut master, b"Coordinator");
    }
    master.write_all(b"q").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert_eq!(
        child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
        Some(0)
    );
}
