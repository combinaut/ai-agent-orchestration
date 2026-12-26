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
    fs::write(home.join("offline"), "").unwrap();
    let saved = restore(home, plan);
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

fn restore(home: &Path, plan: Plan) -> std::path::PathBuf {
    if std::env::var("FAIL_MODE").unwrap() != "resume" {
        let (saved, kept) = plan.restore().unwrap();
        assert!(
            !kept
                .iter()
                .any(|s| s.contains("unlink") && s.contains("combinaut.todo")),
            "{kept:?}"
        );
        return saved;
    }
    let herdr = home.parent().unwrap().join("bin/herdr");
    let script = fs::read(&herdr).unwrap();
    fs::write(&herdr, "#!/bin/sh\nexit 1\n").unwrap();
    let error = plan.restore().unwrap_err().to_string();
    assert!(error.contains("Start Herdr"), "{error}");
    assert!(error.contains("orch uninstall"), "{error}");
    let settings = home.join(".claude/settings.json");
    let edit = format!("{}\n", fs::read_to_string(&settings).unwrap());
    fs::write(&settings, &edit).unwrap();
    fs::write(herdr, script).unwrap();
    let (saved, _) = Plan::load().unwrap().unwrap().restore().unwrap();
    assert_eq!(
        fs::read_to_string(saved.join("files/.claude/settings.json.1")).unwrap(),
        edit
    );
    assert!(error.contains(&saved.display().to_string()));
    saved
}
