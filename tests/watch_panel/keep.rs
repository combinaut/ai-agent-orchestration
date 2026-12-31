use super::{
    review::{delivered, due, near_expiry, read},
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
    let id = token(root);
    assert!(keep(root, &id).status.success());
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
    let id = token(root);
    assert!(!keep(root, &id).status.success());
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

fn token(root: &Path) -> String {
    let message = fs::read_to_string(root.join("messages")).unwrap();
    let command = message.split_once("orch todo keep ").unwrap().1;
    command.split_whitespace().next().unwrap().into()
}

#[test]
fn keep_during_first_send_wins() {
    during_send(false);
}

#[test]
fn keep_during_repeat_send_wins() {
    during_send(true);
}

fn during_send(repeat: bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    due(root);
    agents(root);
    let state = root.join(".claude/coordinator/user-todo.state.json");
    let id = "workspace-w1.md\0Deploy?";
    if repeat {
        run(root, "inbox");
        let mut data = read(root);
        data["review"]["entries"][id]["confirmed"] = 1.into();
        data["review"]["sent"]["w1"] = 1.into();
        data["review"]["attempts"]["w1"] = 1.into();
        fs::write(&state, data.to_string()).unwrap();
        run(root, "todo");
    }
    let script = format!(
        r#"#!/bin/sh
id=${{5##*orch todo keep }}
'{}' todo keep "$id" && echo kept > "$HOME/kept""#,
        env!("CARGO_BIN_EXE_orch")
    );
    fs::write(root.join("codex"), script).unwrap();
    run(root, "inbox");
    assert!(root.join("kept").exists());
    let entry = read(root)["review"]["entries"][id].clone();
    assert!(entry["confirmed"].as_i64().is_some_and(|t| t > 1));
}
