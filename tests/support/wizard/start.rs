use super::*;
use std::{io::Write, os::unix::fs::PermissionsExt};

fn fake(root: &Path, name: &str, script: &str) {
    let path = root.join("bin").join(name);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn double_enter_on_plan_does_not_start_coordinator() {
    let tmp = home();
    let root = tmp.path();
    providers(root);
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(&[b'\r'; 6]).unwrap();
    screen.wait_for(&mut master, "Plan:");
    master.write_all(b"\r\r").unwrap();
    screen.wait_for(&mut master, DONE);
    master.write_all(b"\x1b").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(exit(&child).success());
    assert!(!root.join("focused").exists());
}

#[test]
fn escape_skips_start_after_sign_in_checks() {
    let tmp = home();
    let root = tmp.path();
    providers(root);
    fake(root, "codex", "exit 1");
    fake(root, "agy", "test \"$*\" = 'usage --json'");
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(&[b'\r'; 11]).unwrap();
    let done = screen.wait_for(&mut master, DONE);
    assert!(
        done.contains("Codex: not signed in yet. Enter signs you in"),
        "{done}"
    );
    master.write_all(b"\x1b").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(exit(&child).success());
    assert!(!root.join("focused").exists());
}

#[test]
fn failed_start_reports_failure_after_setup() {
    let tmp = home();
    let root = tmp.path();
    fake(root, "claude", "exit 1");
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(&[b'\r'; 7]).unwrap();
    screen.wait_for(&mut master, DONE);
    master.write_all(b"\r").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(!exit(&child).success());
    assert!(root.join(".claude/orchestration.toml").is_file());
}

pub(super) fn providers(root: &Path) {
    fake(root, "claude", "test \"$*\" = 'auth status'");
    fake(root, "gh", "exit 0");
    fake(
        root,
        "herdr",
        r#"case "$*" in
    "agent list") echo '{"result":{"agents":[{"pane_id":"p","tokens":{"role":"coordinator"}}]}}' ;;
    "agent focus p") touch "$HOME/focused"; echo '{"result":{"agent":{"pane_id":"p"}}}' ;;
    "") exit 0 ;;
    *) exit 1 ;;
esac"#,
    );
}

#[test]
fn failed_watcher_registration_allows_sign_in_and_start() {
    let tmp = home();
    let root = tmp.path();
    failing_watcher_fixture(root);
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(b"\r\r\r\r\r/answer/socket\r\r").unwrap();
    let done = screen.wait_for(&mut master, DONE);
    assert!(
        done.contains("Set watchers.service = false to run without services."),
        "{done}"
    );
    assert!(
        done.contains("Claude: not signed in yet. Enter signs you in"),
        "{done}"
    );
    master.write_all(b"\r").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(exit(&child).success());
    assert!(root.join("signed-in").is_file());
    assert!(root.join("focused").is_file());
}

fn failing_watcher_fixture(root: &Path) {
    providers(root);
    fake(
        root,
        "claude",
        r#"case "$*" in
    'auth status') test -f "$HOME/signed-in" ;;
    'auth login') touch "$HOME/signed-in" ;;
    *) exit 1 ;;
esac"#,
    );
    for name in ["launchctl", "systemctl"] {
        fake(
            root,
            name,
            r#"case "$*" in
    'bootstrap '*context.plist|'--user enable --now '*context.service) exit 1 ;;
    print*|*is-active*|*is-enabled*) exit 1 ;;
esac"#,
        );
    }
    fs::write(
        root.join(".claude/orchestration.toml"),
        "watchers.service=true\npr.author='me'\nmodels.coordinator='c'\nmodels.architect='a'\n",
    )
    .unwrap();
}

#[test]
fn escape_during_verification_reports_completion() {
    let tmp = home();
    let root = tmp.path();
    providers(root);
    fake(
        root,
        "gh",
        "if [ \"$1\" = auth ]; then exec /bin/sleep 10; fi",
    );
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(&[b'\r'; 7]).unwrap();
    screen.wait_for(&mut master, "Checking GitHub sign-in");
    master.write_all(b"\x1b").unwrap();
    let text = terminal::picture(&mut master, b"Run orch start.");
    assert!(text.contains("Setup finished"), "{text}");
    assert!(exit(&child).success());
}
