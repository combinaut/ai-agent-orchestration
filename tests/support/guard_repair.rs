use super::*;
#[test]
fn doctor_repairs_missing_guard_scripts() {
    let tmp = fixture();
    let root = tmp.path();
    setup(root, &[]);
    for name in [SETTINGS, "home/.codex/hooks.json"] {
        let path = root.join(name);
        let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let hook =
            serde_json::json!({"type":"command","command":"python3 ~/.claude/hooks/guard-bash.py"});
        let group = serde_json::json!({"matcher":"^Bash$","hooks":[hook]});
        doc["hooks"]["PreToolUse"]
            .as_array_mut()
            .unwrap()
            .push(group);
        fs::write(path, doc.to_string()).unwrap();
    }
    let check = check_hook(root, "Guard hooks");
    assert!(check["message"].as_str().unwrap().contains("guard-bash.py"));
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
