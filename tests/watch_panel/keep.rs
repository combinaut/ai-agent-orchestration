use super::{
    review::{delivered, near_expiry},
    run,
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn agents(root: &Path) {
    let script = r#"#!/bin/sh
case "$1" in
    workspace) echo '{"result":{"workspaces":[{"workspace_id":"w1"}]}}' ;;
    agent) echo '{"result":{"agents":[{"name":"new","pane_id":"p1","workspace_id":"w1","tokens":{"role":"architect"}}]}}' ;;
    pane)
        if [ "$2" = list ]; then
            echo '{"result":{"panes":[{"pane_id":"p1","workspace_id":"w1"}]}}'
        else
            echo '{"result":{"process_info":{"pane_id":"p1","foreground_processes":[{"pid":'"$PPID"'}]}}}'
        fi ;;
esac
"#;
    for (name, text) in [("herdr", script), ("ps", "#!/bin/sh\necho \"$PPID 0\"\n")] {
        let file = root.join(name);
        fs::write(&file, text).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
    }
}

#[test]
fn keep_restores_the_original_wait_after_a_recycle() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    delivered(root);
    near_expiry(root);
    run(root, "todo");
    let output = root.join(".claude/coordinator/user-todo.md");
    assert_eq!(
        fs::read_to_string(&output).unwrap(),
        "Nothing waits on you.\n"
    );
    agents(root);
    let message = fs::read_to_string(root.join("messages")).unwrap();
    let command = message.split_once("orch todo keep ").unwrap().1;
    let id = command.split_whitespace().next().unwrap();
    assert!(keep(root, id).status.success());
    run(root, "todo");
    let text = fs::read_to_string(output).unwrap();
    assert!(text.contains("## new <!-- workspace-w1.md -->") && text.contains("Deploy?"));
    assert!(
        !fs::read_to_string(root.join("todo.alerts"))
            .unwrap_or_default()
            .contains("TODO 1 new")
    );
}

#[test]
fn keep_rejects_a_different_architect() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    delivered(root);
    agents(root);
    let script = fs::read_to_string(root.join("herdr")).unwrap();
    let script = script.replace("w1", "w2");
    let script = script.replace(
        r#""agents":["#, r#""agents":[{"name":"Kit","pane_id":"p1","workspace_id":"w1","tokens":{"role":"architect"}},"#,
    );
    fs::write(root.join("herdr"), script).unwrap();
    let message = fs::read_to_string(root.join("messages")).unwrap();
    let id = message
        .split_once("orch todo keep ")
        .unwrap()
        .1
        .split_whitespace()
        .next()
        .unwrap();
    assert!(!keep(root, id).status.success());
}

fn keep(root: &Path, id: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .args(["todo", "keep", id])
        .output()
        .unwrap()
}
