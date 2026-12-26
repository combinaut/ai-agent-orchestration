//! Check round trips through watcher exports and the delivery cursor.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
fn run(root: &Path, mode: &str) {
    let output = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .args(["watch", mode, "--once", "--state-dir"])
        .arg(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
fn data(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
#[test]
fn old_cursor_only_imports_unseen_lines() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cursor = root.join("coordinator-deliver.cursor");
    fs::write(&cursor, r#"{"answers":{"seq":1}}"#).unwrap();
    let event = |seq| json!({"seq":seq,"line":json!({"mode":"answers","events":[format!("ANSWER test: {seq}")]}).to_string()});
    fs::write(
        root.join("answers.json"),
        json!({"events":[event(1),event(2)],"before":{},"fails":0}).to_string(),
    )
    .unwrap();
    run(root, "answers");
    assert_eq!(
        data(&root.join("answers.json"))["events"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    run(root, "inbox");
    run(root, "inbox");
    let lines = fs::read_to_string(root.join("coordinator-feed.log")).unwrap();
    assert_eq!(lines.lines().count(), 1);
    assert!(lines.contains("ANSWER test: 2"));
    assert_eq!(data(&cursor)["answers"]["seq"], 2);
}
#[test]
fn claims_are_published_in_order_and_orphans_removed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let questions = root.join(".claude/coordinator/questions");
    fs::create_dir_all(&questions).unwrap();
    for (slug, n) in [("z", 1), ("a", 2)] {
        fs::write(questions.join(format!("{slug}.md")), "?").unwrap();
        fs::write(
            questions.join(format!("{slug}.{n:020}-{n:032x}.answer.processing")),
            "yes",
        )
        .unwrap();
    }
    let orphan = questions.join("orphan.answer");
    fs::write(&orphan, "gone").unwrap();
    run(root, "answers");
    assert!(!orphan.exists());
    let state = data(&root.join("answers.json"));
    assert_eq!(state["fails"], 0);
    assert_eq!(state["before"]["committed"].as_array().unwrap().len(), 2);
    let batch: Value = serde_json::from_str(state["events"][0]["line"].as_str().unwrap()).unwrap();
    assert_eq!(batch["events"], json!(["ANSWER z: yes", "ANSWER a: yes"]));
}
#[test]
fn stale_binding_is_reported_once() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let bindings = root.join(".claude/coordinator/watchers/bindings");
    fs::create_dir_all(&bindings).unwrap();
    let path = bindings.join("architect-w1.json");
    fs::write(
        &path,
        r#"{"session_id":"old","pid":2147483647,"socket":"x","proc_start":"then"}"#,
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::copy(&path, bindings.join("architect-w2.json")).unwrap();
    let herdr = root.join("herdr");
    fs::write(
        &herdr,
        r#"#!/bin/sh
echo '{"result":{"workspaces":[{"workspace_id":"w1"}]}}'"#,
    )
    .unwrap();
    fs::set_permissions(herdr, fs::Permissions::from_mode(0o700)).unwrap();
    run(root, "inbox");
    run(root, "inbox");
    let lines = fs::read_to_string(root.join("coordinator-feed.log")).unwrap();
    assert_eq!(lines.lines().count(), 1);
    assert!(lines.contains("bindings: BINDING STALE old w1 (start)"));
}
#[test]
fn old_outbox_and_unwritten_feed_survive_cursor_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let now = jiff::Timestamp::now();
    let stamp = now.strftime("%FT%T%z").to_string();
    let cursor = root.join("coordinator-deliver.cursor");
    let legacy = json!({"outbox":[{"binding":"bindings/architect-w1.json","text":"owner alert","at":now.as_second(),"tried":now.as_second()}],"pending_feed":{"lines":[format!("{stamp} answers: ANSWER tag: yes (start)")],"fed":false}});
    for _ in 0..2 {
        fs::write(&cursor, legacy.to_string()).unwrap();
        run(root, "inbox");
    }
    assert!(data(&cursor)["pending_feed"].is_null());
    let db = rusqlite::Connection::open(root.join("state.db")).unwrap();
    let count: i64 = db
        .query_row(
            "SELECT count(*) FROM outbox WHERE mode='native' AND alert LIKE '%owner alert%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
    let feed = fs::read_to_string(root.join("coordinator-feed.log")).unwrap();
    assert_eq!(feed.lines().count(), 1);
    assert!(feed.contains("ANSWER tag: yes"));
}
