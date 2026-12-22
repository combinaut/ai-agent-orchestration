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
    terminal::picture(&mut master, b"\x1b[?2026l");
    master.write_all(&[b'\r'; 6]).unwrap();
    terminal::picture(&mut master, b"Plan:");
    master.write_all(b"\r\r").unwrap();
    terminal::picture(&mut master, b"Coordinator.");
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
    terminal::picture(&mut master, b"\x1b[?2026l");
    master.write_all(&[b'\r'; 11]).unwrap();
    let done = terminal::picture(&mut master, b"Coordinator.");
    assert!(done.contains("signed") && done.contains("Codex"), "{done}");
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
    terminal::picture(&mut master, b"\x1b[?2026l");
    master.write_all(&[b'\r'; 7]).unwrap();
    terminal::picture(&mut master, b"Coordinator.");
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
