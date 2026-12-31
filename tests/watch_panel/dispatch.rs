use super::{
    peers,
    review::{due, read},
    run,
};
use std::fs;

#[test]
fn missing_binding_defers_checks_until_bound() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    due(root);
    let binding = root.join(".claude/coordinator/watchers/bindings/architect-w1.json");
    let saved = root.join("saved");
    fs::rename(&binding, &saved).unwrap();
    run(root, "inbox");
    run(root, "todo");
    assert!(read(root)["review"]["attempts"]["w1"].is_null());
    fs::rename(saved, binding).unwrap();
    run(root, "todo");
    run(root, "inbox");
    assert!(root.join("messages").exists());
}

#[test]
fn delivery_allows_a_concurrent_scan() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    due(root);
    fs::write(root.join("codex"), format!(
        "#!/bin/sh\n'{}' watch todo --once --state-dir \"$HOME\" && echo ok > \"$HOME/scanned\"",
        env!("CARGO_BIN_EXE_orch")
    )).unwrap();
    run(root, "inbox");
    assert!(root.join("scanned").exists());
    assert!(read(root)["review"]["entries"]["workspace-w1.md\0Deploy?"]["last_live"].is_number());
}

#[test]
fn new_wait_while_absent_is_announced_once_on_return() {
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
    fs::write(
        coord.join("user-todo.state.json"),
        r#"{"absent_since":{"workspace-w1.md":1}}"#,
    )
    .unwrap();
    fs::write(
        status.join("workspace-w1.md"),
        "## Waits on the user\n- Ship?",
    )
    .unwrap();
    run(root, "todo");
    peers(root);
    run(root, "todo");
    run(root, "todo");
    let alerts = fs::read_to_string(root.join("todo.alerts")).unwrap_or_default();
    assert_eq!(
        alerts.matches("TODO 1 new: workspace-w1.md: Ship?").count(),
        1
    );
}

#[test]
fn watcher_keeps_pane_questions_in_an_inactive_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let coord = root.join(".claude/coordinator");
    fs::create_dir_all(coord.join("status")).unwrap();
    peers(root);
    fs::write(root.join("herdr"), r#"#!/bin/sh
echo '{"result":{"agents":[{"name":"Worker","workspace_id":"w1","tokens":{"role":"worker"},"orch_questions":["Proceed?"]}]}}'"#).unwrap();
    fs::write(
        coord.join("user-todo.state.json"),
        r#"{"absent_since":{"workspace-w1.md":1}}"#,
    )
    .unwrap();
    run(root, "todo");
    assert!(
        fs::read_to_string(coord.join("user-todo.md"))
            .unwrap()
            .contains("Proceed?")
    );
}
