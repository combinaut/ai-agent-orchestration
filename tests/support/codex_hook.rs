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
    let text = fs::read_to_string(hooks).unwrap();
    assert!(text.contains("orch guard --codex") && !text.contains("partial"));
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
        let path = root.join("home/.codex/hooks.json");
        assert_eq!(path.exists(), preexisting);
        if preexisting {
            let hooks = fs::read_to_string(path).unwrap();
            assert!(hooks.contains("herdr-agent-state.sh"));
        }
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
        assert!(message.contains("Run orch setup"), "{message}");
        let mut plan = tempfile::tempfile().unwrap();
        serde_json::to_writer(&mut plan, &[["setup", repair]]).unwrap();
        plan.rewind().unwrap();
        let mut cmd = command(root, &["doctor-batch"]);
        cmd.stdin(plan).stderr(tempfile::tempfile().unwrap());
        output(cmd);
        assert_eq!(check_hook(root, label)["ok"], true);
    }
}

#[test]
fn codex_guard_without_herdr_preserves_personal_hooks() {
    let temp = fixture();
    let root = temp.path();
    let dir = root.join("home/.codex");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("hooks.json");
    let personal =
        serde_json::json!({"matcher":"Bash","hooks":[{"type":"command","command":"mine"}]});
    let original = serde_json::json!({"hooks":{"PreToolUse":[personal]}});
    fs::write(&path, original.to_string()).unwrap();
    for _ in 0..2 {
        let mut cmd = command(root, &["setup"]);
        cmd.env("ORCH_ENV", "none").env("ORCH_PROVIDERS", "codex");
        assert!(output(cmd).contains("/hooks"));
        let doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let groups = doc["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0], personal);
        assert_eq!(groups[1]["matcher"], "Bash");
        assert!(groups[1].to_string().contains("/orch guard --codex"));
    }
    output(command(root, &["uninstall", "--yes"]));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(path).unwrap()).unwrap(),
        original
    );
}

#[test]
fn invalid_guard_inputs_leave_the_home_untouched() {
    for (name, text) in [
        (
            ".codex/rules/orch.rules",
            "# >>> ai-agent-orchestration Codex worker commands\n",
        ),
        (".claude/settings.json", "{bad"),
        (".claude/settings.json", r#"{"hooks":[]}"#),
    ] {
        check_invalid(name, text);
    }
}

fn check_invalid(name: &str, text: &str) {
    let tmp = fixture();
    let root = tmp.path();
    let home = root.join("home");
    let path = home.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    for args in [
        &["setup", "plan", "--source", env!("CARGO_MANIFEST_DIR")][..],
        &["setup"],
    ] {
        let out = command(root, args).output().unwrap();
        assert!(!out.status.success(), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(name),
            "{out:?}"
        );
        assert!(!home.join(".orch").exists());
        assert!(!home.join(".local").exists());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn migration_skips_disabled_plugins_keys_and_hooks() {
    let tmp = fixture();
    let root = tmp.path();
    fs::create_dir(root.join("home/.claude")).unwrap();
    fs::write(
        root.join("home/.claude/orchestration.env"),
        "ORCH_HERDR_TODO_POPUP=0\nORCH_PROVIDERS=claude\n",
    )
    .unwrap();
    let plan = output(command(
        root,
        &["setup", "plan", "--source", env!("CARGO_MANIFEST_DIR")],
    ));
    assert!(
        !plan.contains("todo-plugin") && !plan.contains(CODEX_PLAN),
        "{plan}"
    );
    output(command(root, &["setup"]));
    let keys = fs::read_to_string(root.join("home/.config/herdr/config.toml")).unwrap();
    assert!(!keys.contains("combinaut.todo.open"));
    assert!(!root.join("home/.codex/hooks.json").exists());
    let plugins = fs::read_to_string(root.join("home/plugins")).unwrap();
    assert!(!plugins.contains("todo-plugin"));
}

#[path = "guard_repair.rs"]
mod guard_repair;
