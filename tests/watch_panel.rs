//! Generation and cancellation checks for panel submissions.
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
fn run(root: &Path, mode: &str) {
    assert!(
        Command::new(env!("CARGO_BIN_EXE_orch"))
            .env_clear()
            .env("HOME", root)
            .env("PATH", root)
            .args(["watch", mode, "--once", "--state-dir"])
            .arg(root)
            .status()
            .unwrap()
            .success()
    );
}
fn setup(root: &Path) -> std::path::PathBuf {
    let coord = root.join(".claude/coordinator");
    for name in ["todo-answers", "watchers/bindings", "status"] {
        fs::create_dir_all(coord.join(name)).unwrap();
    }
    fs::write(
        coord.join("status/Kit.md"),
        "## Waits on the user\n- Deploy?",
    )
    .unwrap();
    let dest = coord.join("watchers/bindings/architect-w1.json");
    fs::write(
        &dest,
        r#"{"runtime":"codex","session_id":"00000000-1111-2222-3333-444444444444"}"#,
    )
    .unwrap();
    fs::set_permissions(dest, fs::Permissions::from_mode(0o600)).unwrap();
    peers(root);
    run(root, "todo");
    let data: Value =
        serde_json::from_slice(&fs::read(coord.join("user-todo.state.json")).unwrap()).unwrap();
    let id = "Kit.md\0Deploy?";
    let path = coord.join("todo-answers/key.json");
    let row = json!({"id":"todo-abc","key":"key","item_id":id,"architect":"Kit","text":"Deploy?","answer":"Yes","generation":data["first_seen"][id]});
    fs::write(&path, row.to_string()).unwrap();
    run(root, "todo");
    path
}
#[test]
fn cancel_before_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::remove_file(setup(root)).unwrap();
    run(root, "inbox");
    assert!(!root.join("messages").exists());
}
#[test]
fn stale_generation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root);
    let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    data["generation"] = 1.into();
    fs::write(&path, data.to_string()).unwrap();
    run(root, "inbox");
    assert!(!root.join("messages").exists());
    run(root, "todo");
    assert!(!path.exists());
}
#[test]
fn receipt_after_send() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root);
    run(root, "inbox");
    let text = fs::read_to_string(root.join("messages")).unwrap();
    assert!(text.contains("TODO ANSWER owner=w1 id=todo-abc architect=Kit: Deploy? = Yes"));
    assert!(fs::read_to_string(path).unwrap().contains("delivered_at"));
}
fn peers(root: &Path) {
    for (name, body) in [
        ("codex", r#"echo "$*" >> "$HOME/messages""#),
        (
            "herdr",
            r#"echo '{"result":{"agents":[{"name":"Kit","workspace_id":"w1","tokens":{"role":"architect"}}]}}'"#,
        ),
    ] {
        fs::write(root.join(name), format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(root.join(name), fs::Permissions::from_mode(0o700)).unwrap();
    }
}
