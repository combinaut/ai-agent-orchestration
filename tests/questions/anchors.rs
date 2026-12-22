use super::{command, fixture, read};
use std::{path::Path, process::Command};

const TODO_DECOY: &str = r#"{"pane_id":"other","label":"To-do list"}"#;

fn open_question(d: &Path, rows: &str) -> Command {
    let mut cmd = command(d, true);
    cmd.env("ROWS", rows).args(["why", "why.md"]);
    cmd
}

#[test]
fn open_alias() {
    let root = fixture();
    let d = root.path();
    let anchors = serde_json::json!([
        {"pane_id":"caller","workspace_id":"asking"},
        {"pane_id":"todo","label":"To-do","workspace_id":"coordinator"},
        {"pane_id":"old-question","label":"Q: old","workspace_id":"coordinator"}
    ]);
    assert!(
        open_question(d, &anchors.to_string())
            .status()
            .unwrap()
            .success()
    );
    let calls = read(d, "calls");
    assert_eq!(
        calls
            .lines()
            .filter(|line| line.starts_with("pane split "))
            .collect::<Vec<_>>(),
        ["pane split caller --direction down --no-focus"]
    );
    assert_eq!(read(d, "why.asker-pane"), "caller\n");
    let pane_command = calls
        .lines()
        .find_map(|line| line.strip_prefix("pane run q "))
        .unwrap();
    super::super::pty::run_pane_command(d, pane_command);
    assert!(calls.contains("pane rename q Q: why"));
}

#[test]
fn splits_coordinator_when_no_todo_exists() {
    let root = fixture();
    let d = root.path();
    let rows =
        r#"[{"pane_id":"worker"},{"pane_id":"coordinator","tokens":{"role":"coordinator"}}]"#;
    let out = open_question(d, rows)
        .env("HERDR_PANE_ID", "vanished")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        read(d, "calls")
            .lines()
            .any(|line| line == "pane split coordinator --direction down --no-focus")
    );
}

#[test]
fn splits_exact_todo_label() {
    let root = fixture();
    let d = root.path();
    let todo = r#"{"pane_id":"todo","label":"To-do","terminal_title_stripped":"todo --follow"}"#;
    let rows = format!("[{todo},{TODO_DECOY}]");
    let out = open_question(d, &rows)
        .env_remove("HERDR_PANE_ID")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        read(d, "calls")
            .lines()
            .any(|line| line == "pane split todo --direction down --no-focus")
    );
}

#[test]
fn rejects_todo_label_prefix_as_anchor() {
    let root = fixture();
    let d = root.path();
    let out = open_question(d, &format!("[{TODO_DECOY}]"))
        .env_remove("HERDR_PANE_ID")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(69), "{out:?}");
    assert!(!read(d, "calls").contains("pane split"));
}
