use super::*;

#[test]
fn failed_codex_install_restores_all_three_files() {
    let temp = fixture();
    let root = temp.path();
    let dir = root.join("home/.codex");
    fs::create_dir(&dir).unwrap();
    let config = dir.join("config.toml");
    let hooks = dir.join("hooks.json");
    fs::write(&config, "model = 'fixture'").unwrap();
    fs::write(&hooks, r#"{"hooks":{}}"#).unwrap();
    let mut cmd = command(root, &["setup"]);
    cmd.env("FAIL_HOOK", "codex");
    let text = output(cmd);
    assert!(text.contains("Herdr Codex integration failed"), "{text}");
    assert!(!root.join(CODEX_HOOK).exists());
    assert_eq!(fs::read_to_string(config).unwrap(), "model = 'fixture'");
    assert_eq!(fs::read_to_string(hooks).unwrap(), r#"{"hooks":{}}"#);
    assert!(dir.join("AGENTS.md").is_file());
    assert!(dir.join("rules/orch.rules").is_file());
}

#[test]
fn uninstall_respects_codex_hook_ownership() {
    for preexisting in [false, true] {
        let temp = fixture();
        let root = temp.path();
        if preexisting {
            let mut cmd = setup_sandbox::isolated(root, &root.join("bin/herdr"));
            cmd.args(["integration", "install", "codex"]);
            output(cmd);
        }
        setup(root, &[]);
        assert!(root.join(CODEX_HOOK).is_file());
        assert!(!output(command(root, &["setup", "plan"])).contains(CODEX_PLAN));
        let summary = output(command(root, &["uninstall", "--yes"]));
        assert_eq!(summary.contains("Herdr Codex integration"), !preexisting);
        assert_eq!(root.join(CODEX_HOOK).exists(), preexisting);
        let hooks = fs::read_to_string(root.join("home/.codex/hooks.json")).unwrap();
        assert_eq!(hooks.contains("herdr-agent-state.sh"), preexisting);
    }
}

fn check_hook(root: &Path, label: &str) -> serde_json::Value {
    let out = command(root, &["doctor", "--json"]).output().unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(doc["checks"][label]["ok"].is_boolean(), "{doc}");
    doc["checks"][label].clone()
}

#[test]
fn doctor_warns_about_missing_and_outdated_hooks_and_repairs_them() {
    for (label, hook, settings, repair, warning) in [
        (
            "Herdr Claude integration",
            HOOK,
            SETTINGS,
            "herdr-claude",
            "Architects cannot hand over",
        ),
        (
            "Herdr Codex integration",
            CODEX_HOOK,
            "home/.codex/hooks.json",
            "herdr-codex",
            "Codex workers get no warning when their memory is full",
        ),
    ] {
        check_repairs(label, hook, settings, repair, warning);
    }
}

fn check_repairs(label: &str, hook: &str, settings: &str, repair: &str, warning: &str) {
    let temp = fixture();
    let root = temp.path();
    setup(root, &[]);
    for issue in ["missing", "outdated", "missing registration"] {
        match issue {
            "missing" => fs::remove_file(root.join(hook)).unwrap(),
            "outdated" => fs::write(root.join(hook), "old").unwrap(),
            _ => fs::write(root.join(settings), "{}").unwrap(),
        }
        let check = check_hook(root, label);
        assert_eq!(check["ok"], false);
        let message = check["message"].as_str().unwrap();
        assert!(
            message.contains(issue.split_whitespace().next().unwrap()) && message.contains(warning),
            "{message}"
        );
        let mut plan = tempfile::tempfile().unwrap();
        serde_json::to_writer(&mut plan, &[["setup", repair]]).unwrap();
        plan.rewind().unwrap();
        let mut cmd = command(root, &["doctor-batch"]);
        cmd.stdin(plan).stderr(tempfile::tempfile().unwrap());
        output(cmd);
        assert_eq!(check_hook(root, label)["ok"], true);
    }
}
