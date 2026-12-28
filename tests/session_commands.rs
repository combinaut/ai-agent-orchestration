//! Session commands operate on the caller's registry.
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn orch(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin");
    cmd
}

#[test]
fn recipient_binding_is_private_and_workspace_scoped() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = root.join(".claude/coordinator/watchers/bindings");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(root.join(".claude/sessions")).unwrap();
    fs::write(
        root.join(".claude/sessions/123.json"),
        r#"{"messagingSocketPath":"/tmp/123.sock","sessionId":"sid","procStart":1}"#,
    )
    .unwrap();
    let path = dir.join("architect-w1.json");
    let mut cmd = orch(root);
    cmd.args(["bind-self", "--output"])
        .arg(&path)
        .env("CLAUDE_CODE_MESSAGING_SOCKET", "/tmp/123.sock")
        .env("CLAUDE_CODE_MESSAGING_TOKEN", "private-value");
    assert!(
        !cmd.env("HERDR_WORKSPACE_ID", "w2")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!path.exists());
    let out = cmd.env("HERDR_WORKSPACE_ID", "w1").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(!format!("{out:?}").contains("private-value"));
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!cmd.output().unwrap().status.success());
}

#[test]
fn recipient_binding_requires_a_session_process_mark() {
    let tmp = tempfile::tempdir().unwrap();
    let bindings = tmp.path().join(".claude/coordinator/watchers/bindings");
    let sessions = tmp.path().join(".claude/sessions");
    fs::create_dir_all(&bindings).unwrap();
    fs::create_dir_all(&sessions).unwrap();
    let path = bindings.join("coordinator.json");
    let mut cmd = orch(tmp.path());
    cmd.args(["bind-self", "--output"])
        .arg(&path)
        .env("CLAUDE_CODE_MESSAGING_SOCKET", "/tmp/123.sock")
        .env("CLAUDE_CODE_MESSAGING_TOKEN", "private-value");
    for (proc_start, started_at) in [(None, None), (Some(1), Some(2)), (None, Some(2))] {
        let mut record = json!({"messagingSocketPath":"/tmp/123.sock","sessionId":"sid","pid":123});
        if let Some(mark) = proc_start {
            record["procStart"] = json!(mark);
        }
        if let Some(mark) = started_at {
            record["startedAt"] = json!(mark);
        }
        fs::write(sessions.join("123.json"), record.to_string()).unwrap();
        let out = cmd.output().unwrap();
        if let Some(mark) = proc_start.or(started_at) {
            assert!(out.status.success(), "{out:?}");
            let binding: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(binding["proc_start"], mark);
        } else {
            assert!(!out.status.success());
            assert!(String::from_utf8_lossy(&out.stderr).contains("procStart or startedAt"));
            assert!(!path.exists());
        }
    }
}

#[test]
fn initiative_requires_live_session_and_filled_handoff() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = root.join(".claude/sessions");
    fs::create_dir_all(&dir).unwrap();
    let path = root.join("handoff_demo.md");
    let mut cmd = orch(root);
    cmd.args(["initiative-check", "--architect", "Test", "--handoff"])
        .arg(&path);
    assert_eq!(cmd.output().unwrap().status.code(), Some(2));
    let row = serde_json::json!({"pid":std::process::id(),"name":"Test","startedAt":1000});
    fs::write(dir.join("test.json"), row.to_string()).unwrap();
    fs::write(
        root.join("initiative_demo.md"),
        "## The plan\n1. Go <- WE ARE HERE\n## Current stage\n2026-12-21 11:15",
    )
    .unwrap();
    fs::write(&path, "").unwrap();
    assert_eq!(cmd.output().unwrap().status.code(), Some(1));
    fs::write(&path, "Big picture changes since last handoff: none").unwrap();
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"OK initiative_demo.md\n");
}

#[test]
fn composer_distinguishes_hints_input_and_unknown() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = tmp.path().join("herdr");
    for (screen, code) in [
        ("───\n❯ draft\n───", 1),
        ("───\n❯ \x1b[2mhint\n───", 0),
        ("missing", 2),
    ] {
        fs::write(&bin, format!("#!/bin/sh\nprintf '%s' '{screen}'")).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        let out = orch(tmp.path())
            .env("HERDR_BIN_PATH", &bin)
            .args(["composer-state", "p1"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
    }
}
