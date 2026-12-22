use super::*;
use std::{io::Write, os::unix::fs::PermissionsExt};

pub(super) fn fake(root: &Path, name: &str, script: &str) {
    let path = root.join("bin").join(name);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn escape_skips_start_after_sign_in_checks() {
    let tmp = home();
    let root = tmp.path();
    fake(root, "orch", "touch \"$HOME/started\"");
    fake(root, "claude", "test \"$*\" = 'auth status'");
    fake(root, "codex", "exit 1");
    fake(root, "agy", "test \"$*\" = 'usage --json'");
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    terminal::picture(&mut master, b"\x1b[?2026l");
    master.write_all(&[b'\r'; 11]).unwrap();
    let done = terminal::picture(&mut master, b"/coordinate");
    assert!(done.contains("signed") && done.contains("login"), "{done}");
    master.write_all(b"\x1b").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(exit(&child).success());
    assert!(!root.join("started").exists());
}

#[test]
fn failed_start_reports_failure_after_setup() {
    let tmp = home();
    let root = tmp.path();
    fake(root, "orch", "exit 7");
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    terminal::picture(&mut master, b"\x1b[?2026l");
    master.write_all(&[b'\r'; 8]).unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(!exit(&child).success());
    assert!(root.join(".claude/orchestration.toml").is_file());
}
