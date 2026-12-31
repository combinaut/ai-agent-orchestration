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
fn setup(root: &Path, architect: &str) -> std::path::PathBuf {
    let coord = root.join(".claude/coordinator");
    for name in ["todo-answers", "watchers/bindings", "status"] {
        fs::create_dir_all(coord.join(name)).unwrap();
    }
    fs::write(
        coord.join(format!("status/{architect}.md")),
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
    queue(root, architect, "key", "todo-abc")
}
fn queue(root: &Path, architect: &str, key: &str, submission: &str) -> std::path::PathBuf {
    let coord = root.join(".claude/coordinator");
    let data: Value =
        serde_json::from_slice(&fs::read(coord.join("user-todo.state.json")).unwrap()).unwrap();
    let id = format!("{architect}.md\0Deploy?");
    let path = coord.join(format!("todo-answers/{key}.json"));
    let row = json!({"id":submission,"key":key,"item_id":id,"architect":architect,"text":"Deploy?","answer":"Yes","generation":data["first_seen"][&id]});
    fs::write(&path, row.to_string()).unwrap();
    run(root, "todo");
    path
}
#[test]
fn cancel_before_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::remove_file(setup(root, "Kit")).unwrap();
    run(root, "inbox");
    assert!(!root.join("messages").exists());
}
#[test]
fn stale_generation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root, "Kit");
    let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    data["generation"] = 1.into();
    fs::write(&path, data.to_string()).unwrap();
    run(root, "inbox");
    assert!(!root.join("messages").exists());
    run(root, "todo");
    assert!(!path.exists());
}
#[path = "watch_panel/questions.rs"]
mod questions;

#[test]
fn owner_departure_and_return_do_not_announce_a_new_wait() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let coord = root.join(".claude/coordinator");
    let status = coord.join("status");
    fs::create_dir_all(&status).unwrap();
    peers(root);
    run(root, "todo");
    fs::write(
        root.join("herdr"),
        "#!/bin/sh\necho '{\"result\":{\"agents\":[]}}'",
    )
    .unwrap();
    let state = coord.join("user-todo.state.json");
    fs::write(&state, r#"{"absent_since":{"workspace-w1.md":1}}"#).unwrap();
    fs::write(
        status.join("workspace-w1.md"),
        "## Waits on the user\n- Ship?",
    )
    .unwrap();
    run(root, "todo");
    let output = coord.join("user-todo.md");
    assert_eq!(
        fs::read_to_string(&output).unwrap(),
        "Nothing waits on you.\n"
    );
    peers(root);
    run(root, "todo");
    assert!(fs::read_to_string(output).unwrap().contains("Ship?"));
    assert!(
        !fs::read_to_string(root.join("todo.alerts"))
            .unwrap_or_default()
            .contains("TODO 1 new")
    );
}

#[test]
fn workspace_status_routes_answer_to_its_architect() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root, "workspace-w1");
    run(root, "inbox");
    let text = fs::read_to_string(root.join("messages")).unwrap();
    assert!(text.contains(
        "TODO ANSWER owner=w1 id=todo-abc architect=workspace-w1: Deploy? = Yes. No reply needed."
    ));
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

#[test]
fn unbound_panel_answer_goes_to_coordinator() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root, "Kit");
    let bindings = root.join(".claude/coordinator/watchers/bindings");
    fs::rename(
        bindings.join("architect-w1.json"),
        bindings.join("coordinator.json"),
    )
    .unwrap();
    run(root, "inbox");
    assert!(
        fs::read_to_string(root.join("messages"))
            .unwrap()
            .contains("TODO ANSWER owner=w1")
    );
    assert!(fs::read_to_string(path).unwrap().contains("delivered_at"));
}

#[test]
fn unbound_owner_only_retries_feed_actions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    peers(root);
    run(root, "inbox");
    let db = rusqlite::Connection::open(root.join("state.db")).unwrap();
    let now = jiff::Timestamp::now().as_second();
    for (mode, text) in [
        ("pulls", "CLOSED a/b#1 owner=w1"),
        ("pulls", "RED a/b#2 owner=w1"),
        ("workers", "WORKER QUESTION p1 owner=w1 id=q"),
    ] {
        let body = json!({"text":text,"owner":"w1","reason":"start"});
        db.execute(
            "INSERT INTO outbox(mode,at,alert,due) VALUES(?,?,?,0)",
            rusqlite::params![mode, now, body.to_string()],
        )
        .unwrap();
    }
    coordinator(root);
    run(root, "inbox");
    let remaining: i64 = db
        .query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))
        .unwrap();
    assert_eq!(remaining, 1);
    let messages = fs::read_to_string(root.join("messages")).unwrap();
    assert_eq!(messages.lines().count(), 1);
    assert!(messages.contains("WORKER QUESTION"));
    assert!(
        fs::read_to_string(root.join("coordinator-feed.log"))
            .unwrap()
            .contains("CLOSED a/b#1")
    );
}

fn coordinator(root: &Path) {
    let bindings = root.join(".claude/coordinator/watchers/bindings");
    fs::create_dir_all(&bindings).unwrap();
    let path = bindings.join("coordinator.json");
    fs::write(
        &path,
        r#"{"runtime":"codex","session_id":"00000000-1111-2222-3333-444444444444"}"#,
    )
    .unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn corrupt_state_discards_unverifiable_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root, "Kit");
    fs::write(root.join(".claude/coordinator/user-todo.state.json"), "{").unwrap();
    run(root, "inbox");
    assert!(!root.join("messages").exists());
    assert!(!fs::read_to_string(path).unwrap().contains("delivered_at"));
    let db = rusqlite::Connection::open(root.join("state.db")).unwrap();
    let pending: i64 = db
        .query_row("SELECT count(*) FROM outbox WHERE mode='todo'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(pending, 0);
}
