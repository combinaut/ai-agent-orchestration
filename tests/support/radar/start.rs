use super::*;

fn deferred(root: &Path) -> Command {
    let mut cmd = prepare(root, "local", false);
    fs::write(root.join("plugins"), r#"{"result":{"plugins":[]}}"#).unwrap();
    let out = run(cmd.env("FAIL", "action"), true);
    assert_eq!(
        out.matches("Sidebar starts the next time Herdr starts")
            .count(),
        1
    );
    assert!(out.contains("failed: No module named tomllib"), "{out}");
    assert!(root.join(".orch/setup/journal/pending-sidebar").is_file());
    assert!(out.contains("@step done"), "{out}");
    assert!(root.join(".orch/setup/journal/complete").exists());
    calls(root);
    cmd.env_remove("FAIL");
    cmd
}

#[test]
fn failed_live_start_finishes_and_retries_once() {
    let tmp = home();
    let root = tmp.path();
    let mut cmd = deferred(root);
    run(&mut cmd, true);
    assert!(calls(root).contains("plugin action invoke combinaut.agents.start"));
    assert!(!root.join(".orch/setup/journal/pending-sidebar").exists());
    run(&mut cmd, true);
    assert!(!calls(root).contains("plugin action invoke combinaut.agents.start"));
}

#[test]
fn failed_first_start_resumes_after_activation() {
    let tmp = home();
    let root = tmp.path();
    let mut cmd = deferred(root);
    fs::remove_file(root.join(".orch/setup/journal/pending-sidebar")).unwrap();
    let order = "agent-order-0c27d383ae79553e";
    for ext in ["json", "lock", "renderer", "start"] {
        fs::write(root.join(format!(".claude/{order}.{ext}")), "{}").unwrap();
    }
    fs::write(root.join(".claude/sidebar.txt"), "shop").unwrap();
    run(&mut cmd, true);
    assert!(calls(root).contains("plugin action invoke combinaut.agents.start"));
    let state = root.join(".orch/state/sidebar");
    assert_eq!(
        fs::read_to_string(state.join(format!("{order}.json"))).unwrap(),
        "{}"
    );
    assert_eq!(
        fs::read_to_string(state.join("sidebar.txt")).unwrap(),
        "shop"
    );
    run(&mut cmd, true);
    assert!(!calls(root).contains("plugin action invoke combinaut.agents.start"));
}
