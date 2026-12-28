use super::*;
#[test]
fn doctor_repairs_missing_guard_scripts() {
    let tmp = fixture();
    let root = tmp.path();
    setup(root, &[]);
    missing_launchers(root);
    let check = check_hook(root, "Guard hooks");
    for missing in [
        "guard-bash.py",
        "/gone/claude/orch",
        "/gone codex/orch",
        "/gone/gemini/orch",
    ] {
        assert!(
            check["message"].as_str().unwrap().contains(missing),
            "{check}"
        );
    }
    let mut plan = tempfile::tempfile().unwrap();
    serde_json::to_writer(&mut plan, &[["setup", "guards"]]).unwrap();
    plan.rewind().unwrap();
    let mut cmd = command(root, &["doctor-batch"]);
    cmd.stdin(plan).stderr(tempfile::tempfile().unwrap());
    output(cmd);
    assert_eq!(check_hook(root, "Guard hooks")["ok"], true);
    for name in [SETTINGS, "home/.codex/hooks.json"] {
        let text = fs::read_to_string(root.join(name)).unwrap();
        assert!(!text.contains("guard-bash.py") && text.matches("orch guard").count() == 1);
    }
}

fn missing_launchers(root: &Path) {
    for (name, command) in [
        (SETTINGS, "/gone/claude/orch guard"),
        ("home/.codex/hooks.json", "'/gone codex/orch' guard --codex"),
    ] {
        let path = root.join(name);
        let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let hook =
            serde_json::json!({"type":"command","command":"python3 ~/.claude/hooks/guard-bash.py"});
        let duplicate = doc["hooks"]["PreToolUse"][0]["hooks"][0].clone();
        let group = serde_json::json!({"matcher":"^Bash$","hooks":[hook,{"type":"command","command":command}, duplicate]});
        doc["hooks"]["PreToolUse"]
            .as_array_mut()
            .unwrap()
            .push(group);
        fs::write(path, doc.to_string()).unwrap();
    }
    let gemini = root.join("home/.gemini/config/plugins/ai-agent-orchestration/hooks.json");
    let hooks = fs::read_to_string(&gemini).unwrap();
    let mut doc: serde_json::Value = serde_json::from_str(&hooks).unwrap();
    doc["ai-agent-orchestration-guard-bash"]["PreToolUse"][0]["hooks"][0]["command"] =
        serde_json::json!("/gone/gemini/orch guard --agy");
    fs::write(gemini, doc.to_string()).unwrap();
}
