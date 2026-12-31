use super::{
    peers,
    review::{delivered, due, near_expiry, read},
    run,
};
use std::{fs, path::Path, process::Command};

#[test]
fn missing_binding_defers_checks_until_bound() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    due(root);
    let binding = root.join(".claude/coordinator/watchers/bindings/architect-w1.json");
    let saved = root.join("saved");
    fs::rename(&binding, &saved).unwrap();
    assert!(stderr(root, "inbox").contains("todo check for w1: missing binding"));
    assert!(!stderr(root, "todo").contains("missing binding"));
    let mut data = read(root);
    let pause = &mut data["review"]["missing"]["w1"];
    assert_eq!(pause["delay"], 900);
    pause["next"] = jiff::Timestamp::now().as_second().into();
    let state = root.join(".claude/coordinator/user-todo.state.json");
    fs::write(&state, data.to_string()).unwrap();
    assert!(!stderr(root, "todo").contains("missing binding"));
    let mut data = read(root);
    assert_eq!(data["review"]["missing"]["w1"]["delay"], 1800);
    fs::rename(saved, binding).unwrap();
    run(root, "todo");
    run(root, "inbox");
    assert!(!root.join("messages").exists());
    data["review"]["missing"]["w1"]["next"] = jiff::Timestamp::now().as_second().into();
    fs::write(state, data.to_string()).unwrap();
    assert!(stderr(root, "todo").contains("todo check for w1: binding restored"));
    run(root, "todo");
    run(root, "inbox");
    assert!(root.join("messages").exists());
    assert!(read(root)["review"]["missing"]["w1"].is_null());
}

fn stderr(root: &Path, mode: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .args(["watch", mode, "--once", "--state-dir"])
        .arg(root)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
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

#[test]
fn removed_wait_during_send_gets_no_clock() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    due(root);
    let script = format!(
        "#!/bin/sh\necho '## Waits on the user' > \"$HOME/.claude/coordinator/status/workspace-w1.md\"\n'{}' watch todo --once --state-dir \"$HOME\"",
        env!("CARGO_BIN_EXE_orch")
    );
    fs::write(root.join("codex"), script).unwrap();
    run(root, "inbox");
    let data = read(root);
    assert!(data["items"]["workspace-w1.md\0Deploy?"].is_null());
    assert!(data["review"]["entries"]["workspace-w1.md\0Deploy?"].is_null());
}

#[test]
fn successor_gets_four_live_hours_after_the_daily_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    delivered(root);
    near_expiry(root);
    let binding = root.join(".claude/coordinator/watchers/bindings/architect-w1.json");
    let saved = fs::read_to_string(&binding).unwrap();
    fs::write(&binding, saved.replace("444444444444", "555555555555")).unwrap();
    run(root, "todo");
    run(root, "inbox");
    let output = root.join(".claude/coordinator/user-todo.md");
    assert!(fs::read_to_string(output).unwrap().contains("Deploy?"));
    let messages = root.join("messages");
    let initial = fs::read_to_string(&messages).unwrap();
    assert_eq!(initial.matches("orch todo keep").count(), 1);
    let mut data = read(root);
    data["review"]["sent"]["w1"] = 1.into();
    data["review"]["attempts"]["w1"] = 1.into();
    fs::write(
        root.join(".claude/coordinator/user-todo.state.json"),
        data.to_string(),
    )
    .unwrap();
    run(root, "todo");
    run(root, "inbox");
    assert!(
        fs::read_to_string(messages)
            .unwrap()
            .contains("555555555555")
    );
    assert_eq!(
        read(root)["review"]["entries"]["workspace-w1.md\0Deploy?"]["elapsed"],
        72000
    );
}

#[test]
fn daily_reservation_is_persisted_before_native_send() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    due(root);
    fs::write(
        root.join("codex"),
        r#"#!/bin/sh
/bin/cp "$HOME/.claude/coordinator/user-todo.state.json" "$HOME/during""#,
    )
    .unwrap();
    run(root, "inbox");
    let state: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("during")).unwrap()).unwrap();
    assert!(state["review"]["sent"]["w1"].is_number());
}
