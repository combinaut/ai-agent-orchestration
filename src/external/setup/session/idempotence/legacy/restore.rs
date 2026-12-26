use super::{Path, Plan, fs};

pub(super) fn check_restore(home: &Path) {
    let root = home.join(".orch");
    let todo = "state/todo/user-todo.md";
    fs::write(root.join(todo), "new").unwrap();
    fs::write(root.join("state/questions/new"), "new").unwrap();
    let settings = home.join(".claude/settings.json");
    let mut current: serde_json::Value =
        serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    current["personal"] = "new".into();
    fs::write(&settings, current.to_string()).unwrap();
    let plan = Plan::load().unwrap().unwrap();
    assert!(plan.has_legacy());
    let (saved, _) = plan.restore().unwrap();
    check_old(home);
    assert!(saved.join("orch/state/questions/new").is_file());
    assert_eq!(
        fs::read_to_string(saved.join("orch").join(todo)).unwrap(),
        "new"
    );
    assert_eq!(
        fs::read_to_string(saved.join("files/.claude/settings.json")).unwrap(),
        current.to_string()
    );
}

fn check_old(home: &Path) {
    assert!(
        fs::read_to_string(home.join(".claude/settings.json"))
            .unwrap()
            .contains("guard-bash.py")
    );
    assert!(home.join(".claude/hooks/guard-bash.py").is_file());
    assert!(
        fs::read_to_string(home.join("plugins"))
            .unwrap()
            .contains(".claude/ai-agent-orchestration/env/herdr/todo-plugin")
    );
    assert_eq!(
        fs::read_to_string(home.join(".claude/coordinator/user-todo.md")).unwrap(),
        "old"
    );
    assert!(home.join(".claude/coordinator/questions/old").is_file());
}
