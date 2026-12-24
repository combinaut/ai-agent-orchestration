use super::{Path, PermissionsExt, fs, run, sender};

#[test]
fn first_run_prompts_route_once_per_block_to_the_architect() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    setup(root);
    fs::write(root.join("p1"), "Trust this folder?").unwrap();
    fs::write(root.join("p2"), "Terms of Service & Data Use").unwrap();
    fs::write(root.join("p3"), "The prompt reads “Trust this folder?”").unwrap();
    run(root, "workers");
    run(root, "workers");
    fs::write(root.join("p2"), "Ready").unwrap();
    fs::write(root.join("p1"), "Ready").unwrap();
    run(root, "workers");
    fs::write(root.join("p1"), "Trust this folder?").unwrap();
    fs::write(root.join("p2"), "Trust this folder?").unwrap();
    run(root, "workers");
    run(root, "inbox");
    let messages = fs::read_to_string(root.join("messages")).unwrap();
    assert_eq!(
        messages.matches("WORKER BLOCKED p1 first-run").count(),
        2,
        "{messages}"
    );
    assert_eq!(
        messages.matches("WORKER BLOCKED p2 first-run").count(),
        2,
        "{messages}"
    );
    assert!(!messages.contains("WORKER BLOCKED p3 first-run"));
}

fn setup(root: &Path) {
    let bindings = root.join(".claude/coordinator/watchers/bindings");
    fs::create_dir_all(&bindings).unwrap();
    let binding = bindings.join("architect-w1.json");
    fs::write(
        &binding,
        r#"{"runtime":"codex","session_id":"00000000-1111-2222-3333-444444444444"}"#,
    )
    .unwrap();
    fs::set_permissions(binding, fs::Permissions::from_mode(0o600)).unwrap();
    sender(
        root,
        r#"case "$1" in
agent) echo '{"result":{"agents":[{"agent":"codex","pane_id":"p1","workspace_id":"w2","agent_status":"idle"},{"agent":"agy","pane_id":"p2","workspace_id":"w2","agent_status":"blocked"},{"agent":"codex","pane_id":"p3","workspace_id":"w2","agent_status":"idle"}]}}' ;;
workspace) echo '{"result":{"workspaces":[{"workspace_id":"w2","tokens":{"owner":"w1"}}]}}' ;;
pane) /bin/cat "$HOME/$3" ;;
esac"#,
    );
    fs::rename(root.join("codex"), root.join("herdr")).unwrap();
    sender(root, r#"echo "$*" >> "$HOME/messages""#);
}
