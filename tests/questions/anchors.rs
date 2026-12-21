use super::{command, fixture, read};
use std::{path::Path, process::Command};

const TODO_DECOY: &str = r#"{"pane_id":"other","label":"To-do list"}"#;

fn open_question(d: &Path, rows: &str) -> Command {
    let mut cmd = command(d, true);
    cmd.env("ROWS", rows).args(["why", "why.md"]);
    cmd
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
