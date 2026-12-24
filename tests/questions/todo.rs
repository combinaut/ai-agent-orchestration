use super::{command, fixture, fs, read};
use std::{path::Path, process::Command};
const OLD: &str = r#"{"pane_id":"old","label":"To-do","tab_id":"past"}"#;
const CURRENT: &str = r#"{"pane_id":"here","label":"To-do","tab_id":"now"}"#;
const CALLER: &str = r#"{"pane_id":"caller","tab_id":"now"}"#;
const OTHER: &str = r#"{"label":"To-do list"},{"label":"Q: To-do"},{"title":"To-do"}"#;

fn pane(d: &Path, rows: &str) -> Command {
    let mut cmd = command(d, false);
    cmd.args(["pane", "todo"])
        .env("ROWS", format!("[{rows}]"))
        .env("ORCH_CLOSED_DIR", d.join("closed"));
    cmd
}
#[test]
fn place_and_reuse() {
    assert!(
        include_str!("../../skills/coordinate/references/startup.md").contains("orch pane todo")
    );
    let root = fixture();
    let d = root.path();
    assert!(pane(d, OTHER).status().unwrap().success());
    for rows in [
        format!("{CALLER},{CURRENT}"),
        format!("{OLD},{CALLER},{CURRENT}"),
    ] {
        let out = pane(d, &rows).output().unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("already open: here"));
    }
    let calls = read(d, "calls");
    assert_eq!(
        calls
            .matches("pane split caller --direction right --no-focus")
            .count(),
        1
    );
    assert_eq!(calls.matches("pane run q ").count(), 1);
    assert!(calls.contains(" todo --follow\npane rename q To-do"));
    assert!(!calls.contains("pane move") && !calls.contains("pane focus"));
}
#[test]
fn move_only() {
    let root = fixture();
    let d = root.path();
    let cmd = || pane(d, &format!("{OLD},{CALLER}"));
    assert!(cmd().status().unwrap().success());
    let out = cmd().env("FAIL", "move").output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("failed to move to-do pane: old"));
    let calls = read(d, "calls");
    assert_eq!(
        calls
            .matches("pane move old --tab now --target-pane caller --split right --no-focus")
            .count(),
        2
    );
    assert!(!calls.contains("pane split") && !calls.contains("pane focus"));
}
#[test]
fn unknown_caller_or_tab() {
    let root = fixture();
    let d = root.path();
    let missing = r#"{"pane_id":"caller"},{"pane_id":"q","label":"To-do"}"#;
    let mut unset = pane(d, OLD);
    unset.env_remove("HERDR_PANE_ID");
    for mut cmd in [pane(d, OLD), pane(d, missing), unset] {
        let out = cmd.output().unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("cannot move"));
    }
    let out = pane(d, "").env_remove("HERDR_PANE_ID").output().unwrap();
    assert_eq!(out.status.code(), Some(69));
    assert!(String::from_utf8_lossy(&out.stderr).contains("HERDR_PANE_ID"));
    assert!(read(d, "calls").lines().all(|s| s == "pane list"));
}
#[test]
fn failed_launch() {
    for step in ["run", "rename", "split"] {
        let root = fixture();
        let d = root.path();
        assert!(!pane(d, "").env("FAIL", step).status().unwrap().success());
        let calls = read(d, "calls");
        assert_eq!(calls.contains("pane run"), step != "split");
        assert_eq!(calls.contains("pane close q"), step != "split");
        assert_eq!(d.join("closed/q").exists(), step != "split");
    }
}
#[test]
fn disable_and_override() {
    let root = fixture();
    let d = root.path();
    let config = d.join("config");
    fs::write(&config, "[herdr]\ntodo_pane=false").unwrap();
    let off = |rows: &str| {
        let mut cmd = pane(d, rows);
        cmd.env("ORCH_CONFIG", &config).env_remove("HERDR_PANE_ID");
        cmd
    };
    let out = off(OTHER).output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("to-do pane is off"));
    assert_eq!(read(d, "calls"), "pane list\n");
    let both = format!("{OLD},{CURRENT}");
    assert!(off(&both).status().unwrap().success());
    assert!(d.join("closed/here").exists() && d.join("closed/old").exists());
    let out = off(&both).env("FAIL", "close").output().unwrap();
    check_close_errors(d, &out);
    assert!(!read(d, "calls").contains("pane split"));
    assert!(
        pane(d, "")
            .env("ORCH_CONFIG", config)
            .env("ORCH_HERDR_TODO_PANE", "1")
            .status()
            .unwrap()
            .success()
    );
    assert!(read(d, "calls").contains("pane split"));
}

fn check_close_errors(d: &Path, out: &std::process::Output) {
    assert_eq!(out.status.code(), Some(1));
    for id in ["here", "old"] {
        assert!(
            String::from_utf8_lossy(&out.stderr)
                .contains(&format!("failed to close to-do pane: {id}"))
        );
        assert_eq!(
            read(d, "calls")
                .matches(&format!("pane close {id}"))
                .count(),
            2
        );
    }
}
