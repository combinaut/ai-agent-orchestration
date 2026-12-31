use super::{peers, queue, run};
use serde_json::{Value, json};
use std::{fs, path::Path};

#[test]
fn owner_departure_and_return_do_not_announce_a_new_wait() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let coord = root.join(".claude/coordinator");
    let status = coord.join("status");
    fs::create_dir_all(&status).unwrap();
    peers(root);
    rewrite(root, "## Waits on the user\n- Ship?");
    run(root, "todo");
    fs::write(
        root.join("herdr"),
        "#!/bin/sh\necho '{\"result\":{\"agents\":[]}}'",
    )
    .unwrap();
    let state = coord.join("user-todo.state.json");
    fs::write(&state, r#"{"absent_since":{"workspace-w1.md":1}}"#).unwrap();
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

const ITEM: &str = "workspace-w1.md\0Deploy?";

fn state(root: &Path) -> std::path::PathBuf {
    root.join(".claude/coordinator/user-todo.state.json")
}

pub(super) fn read(root: &Path) -> Value {
    serde_json::from_slice(&fs::read(state(root)).unwrap()).unwrap()
}

fn visible(root: &Path) -> bool {
    fs::read_to_string(root.join(".claude/coordinator/user-todo.md"))
        .unwrap()
        .contains("Deploy?")
}

fn rewrite(root: &Path, text: &str) {
    let path = root.join(".claude/coordinator/status/workspace-w1.md");
    fs::write(path, text).unwrap();
}

pub(super) fn due(root: &Path) {
    peers(root);
    let coord = root.join(".claude/coordinator");
    let status = coord.join("status");
    fs::create_dir_all(coord.join("todo-answers")).unwrap();
    fs::create_dir_all(&status).unwrap();
    rewrite(root, "## Waits on the user\n- Deploy?\n");
    let bindings = coord.join("watchers/bindings");
    fs::create_dir_all(&bindings).unwrap();
    let dest = bindings.join("architect-w1.json");
    fs::write(
        &dest,
        r#"{"runtime":"codex","session_id":"00000000-1111-2222-3333-444444444444"}"#,
    )
    .unwrap();
    fs::set_permissions(dest, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    fs::write(state(root), json!({"first_seen":{(ITEM):1}}).to_string()).unwrap();
    run(root, "todo");
}

pub(super) fn delivered(root: &Path) {
    due(root);
    run(root, "inbox");
    let message = fs::read_to_string(root.join("messages")).unwrap();
    assert!(
        message.contains("Deploy?") && message.contains("orch todo keep "),
        "{message}"
    );
    assert!(read(root)["review"]["entries"][ITEM]["last_live"].is_number());
}

pub(super) fn near_expiry(root: &Path) {
    let mut data = read(root);
    let entry = &mut data["review"]["entries"][ITEM];
    entry["elapsed"] = json!(86399);
    entry["last_live"] = json!(jiff::Timestamp::now().as_second() - 60);
    fs::write(state(root), data.to_string()).unwrap();
}

#[test]
fn restart_preserves_the_delivered_clock_and_daily_limit() {
    let dir = expired();
    let root = dir.path();
    run(root, "inbox");
    assert!(!visible(root));
    assert_eq!(
        fs::read_to_string(root.join("messages"))
            .unwrap()
            .matches("orch todo keep")
            .count(),
        1
    );
    assert_eq!(read(root)["first_seen"][ITEM], 1);
}

#[test]
fn unreadable_herdr_pauses_the_clock_until_the_next_live_scan() {
    let dir = pending();
    let root = dir.path();
    fs::write(root.join("herdr"), "#!/bin/sh\nexit 1\n").unwrap();
    run(root, "todo");
    assert!(visible(root));
    assert!(read(root)["review"]["entries"][ITEM]["last_live"].is_null());
    peers(root);
    run(root, "todo");
    assert!(visible(root));
}

#[test]
fn queued_answer_wins_at_expiry() {
    let dir = pending();
    let root = dir.path();
    let path = queue(root, "workspace-w1", "key", "todo-abc");
    run(root, "inbox");
    assert!(fs::read_to_string(path).unwrap().contains("delivered_at"));
    assert!(read(root)["review"]["entries"][ITEM].is_null());
}

#[test]
fn failed_delivery_starts_no_clock_and_waits_before_retrying() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    due(root);
    fs::write(
        root.join("codex"),
        "#!/bin/sh\necho tried >> \"$HOME/attempts\"\nexit 1\n",
    )
    .unwrap();
    run(root, "inbox");
    run(root, "todo");
    run(root, "inbox");
    assert_eq!(
        fs::read_to_string(root.join("attempts")).unwrap(),
        "tried\n"
    );
    assert!(visible(root));
    assert!(read(root)["review"]["entries"][ITEM].is_null());
}

fn pending() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    delivered(dir.path());
    near_expiry(dir.path());
    dir
}

fn expired() -> tempfile::TempDir {
    let dir = pending();
    run(dir.path(), "todo");
    assert!(!visible(dir.path()));
    dir
}

#[test]
fn unrelated_edit_keeps_an_expired_wait_hidden() {
    edit_progress(expired().path());
}

#[test]
fn unrelated_edit_preserves_the_live_clock() {
    edit_progress(pending().path());
}

fn edit_progress(root: &Path) {
    let progress = "## Progress\nBuilt.\n## Waits on the user\n- Deploy?\n";
    rewrite(root, progress);
    run(root, "todo");
    assert!(!visible(root));
}

#[test]
fn changed_text_is_a_new_wait_after_expiry() {
    let dir = expired();
    let root = dir.path();
    rewrite(root, "## Waits on the user\n- Ship?\n");
    run(root, "todo");
    let alerts = fs::read_to_string(root.join("todo.alerts")).unwrap();
    assert!(alerts.contains("TODO 1 new: workspace-w1.md: Ship?"));
    assert!(read(root)["review"]["entries"][ITEM].is_null());
}
