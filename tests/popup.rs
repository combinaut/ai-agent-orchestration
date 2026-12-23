//! Terminal lifecycle of the settings popup.
#[path = "support/terminal.rs"]
mod terminal;
use rustix::{
    process::{Pid, Signal, kill_process},
    termios::tcgetattr,
};
use std::{fs::File, io::Write, path::Path, time::Duration};
use subprocess::Exec;
use terminal::{Popup, picture, picture_all, restored, terminal};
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
    assert!(first.contains("Architect order"));
    match action {
        Action::Save => master.write_all(b"\x1b[C aq").unwrap(),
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
        assert_saved(&last);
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
    picture_all(&mut master, &[b"Watchers", b"Settings"]);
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

fn usage_block(home: &Path) -> String {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("statusline")
        .env_clear()
        .env("HOME", home)
        .env("NO_COLOR", "1")
        .env("ORCH_STATUSLINE_BLOCKS", "usage")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap().trim_end().into()
}

#[test]
fn settings_preview_matches_statusline_usage_with_and_without_font() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".claude/coordinator");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("usage-cache.json"), "{}").unwrap();
    let fonts = home.path().join(if cfg!(target_os = "macos") {
        "Library/Fonts"
    } else {
        ".local/share/fonts"
    });
    std::fs::create_dir_all(&fonts).unwrap();
    let (mut master, slave) = terminal();
    let _child = launch_with(home.path(), &slave, &[("NO_COLOR", "1")]);
    picture(&mut master, b"\x1b[?2026l");
    let escapes = regex::Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]").unwrap();
    for tag in ['C', '\u{102000}'] {
        let usage = usage_block(home.path());
        assert!(usage.starts_with(tag), "{usage:?}");
        master.write_all(b"\x1b[C").unwrap();
        let screen = picture(&mut master, b"Chooses");
        let text = escapes.replace_all(&screen, "");
        let preview = text.split("Preview:").nth(1).unwrap();
        assert!(
            preview
                .split_whitespace()
                .collect::<String>()
                .contains(&usage.split_whitespace().collect::<String>()),
            "{text}"
        );
        master.write_all(b"\x1b[D").unwrap();
        picture(&mut master, b"Coordinator");
        std::fs::write(fonts.join("HerdrSidebarIcons-Regular.ttf"), "").unwrap();
    }
}
