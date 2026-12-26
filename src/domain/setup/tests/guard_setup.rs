use super::*;

#[test]
fn invalid_codex_marker_refuses_the_entire_plan() {
    let mut f = fixture();
    f.entries.insert(
        f.layout.codex_rules(),
        Entry::File("# >>> ai-agent-orchestration Codex worker commands\n".into()),
    );
    assert!(refused(&f));
}

#[test]
fn invalid_claude_settings_name_the_file_before_installation() {
    for text in [
        "{broken",
        "[]",
        r#"{"hooks":[]}"#,
        r#"{"hooks":{"PreToolUse":{}}}"#,
    ] {
        let mut f = fixture();
        let path = f.layout.claude_settings();
        f.entries.insert(path.clone(), Entry::File(text.into()));
        assert!(
            matches!(plan(&f).as_slice(),[Action::Refuse(msg)] if msg.contains(path.to_str().unwrap())),
            "{text}"
        );
    }
}

#[test]
fn custom_config_reports_continue() {
    let mut f = fixture();
    f.layout.claude_config = Some("/other".into());
    let settings = json!({"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"command":"orch guard","onFailure":"continue"}]}]}});
    f.entries.insert(
        f.layout.claude_settings(),
        Entry::File(settings.to_string()),
    );
    assert!(guard_failure_notices(&f).any(|s| s.contains("onFailure: continue")));
}

#[test]
fn custom_guard_environment_survives_refresh() {
    let mut f = fixture();
    let path = f.layout.claude_settings();
    for command in [
        "ORCH_CONFIG=/example.env LANG=C orch guard",
        "ORCH_CONFIG=/example.env /personal/orch-other guard",
    ] {
        let settings =
            json!({"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"command":command}]}]}});
        f.entries
            .insert(path.clone(), Entry::File(settings.to_string()));
        let files = documents(&f, &plan(&f)).unwrap();
        assert!(files[&path].contains(command));
    }
}

#[test]
fn migration_respects_provider_and_popup_choices() {
    let mut f = fixture();
    f.settings
        .migrate(
            &f.layout.home,
            Path::new("orchestration.env"),
            "ORCH_PROVIDERS=claude\nORCH_HERDR_TODO_POPUP=0",
        )
        .unwrap();
    assert!(f.settings.disabled.contains("todo"));
    assert_eq!(f.settings.hooks, [HerdrHook::Claude]);
}

#[test]
fn empty_codex_models_disable_inferred_hooks() {
    let settings = Settings::parse(
        "settings.toml".into(),
        "providers.enabled=[]\nmodels.codex_worker=''\nmodels.codex_smart=''",
    )
    .unwrap();
    assert!(!HerdrHook::Codex.enabled(&settings));
}

#[test]
fn agy_upgrade_keeps_personal_hooks() {
    let mut f = fixture();
    let path = f.layout.plugin().join("hooks.json");
    let cmd = "ORCH_CONFIG=/config python3 -I -S ~/.claude/hooks/guard-bash-agy.py";
    let hooks =
        json!([{"type":"command","command":cmd,"timeout":10},{"type":"command","command":"mine"}]);
    let group = json!({"matcher":"run_command|manage_task","hooks":hooks});
    let old = json!({"ai-agent-orchestration-guard-bash":{"PreToolUse":[group]},"personal":{}});
    f.entries.insert(path.clone(), Entry::File(old.to_string()));
    let files = documents(&f, &plan(&f)).unwrap();
    assert!(
        files[&path].contains("mine")
            && files[&path].contains("personal")
            && files[&path].contains("orch guard --agy")
            && !files[&path].contains("guard-bash-agy.py")
    );
}

#[test]
fn doctor_uses_installed_hooks_and_reports_changed_commands() {
    let mut facts = fixture();
    let installed = documents(&facts, &plan(&facts)).unwrap();
    for (path, text) in installed {
        facts.entries.insert(path, Entry::File(text));
    }
    let mut checks = vec![];
    kit_checks(&facts, &mut checks);
    assert!(checks.is_empty());
    for path in [
        facts.layout.claude_settings(),
        facts.layout.codex.join("hooks.json"),
    ] {
        let mut doc: serde_json::Value =
            serde_json::from_str(facts.content(&path).unwrap()).unwrap();
        doc["hooks"]["PreToolUse"][0]["hooks"][0]["command"] = json!("other-command");
        facts.entries.insert(path, Entry::File(doc.to_string()));
    }
    kit_checks(&facts, &mut checks);
    assert_eq!(checks.len(), 2);
    assert!(
        checks
            .iter()
            .all(|check| check.result.message.starts_with("The Bash guard is off"))
    );
    facts
        .settings
        .hooks
        .retain(|hook| *hook == HerdrHook::Claude);
    checks.clear();
    kit_checks(&facts, &mut checks);
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0].name, "Claude Bash guard");
}

#[test]
fn launcher_changes_leave_one_guard_per_tool() {
    let mut f = fixture();
    let direct = f.layout.executable.clone();
    install_guards(&mut f);
    f.layout.executable = "/brew prefix/bin/orch".into();
    install_guards(&mut f);
    f.layout.executable = direct;
    install_guards(&mut f);
}

fn install_guards(f: &mut Facts) {
    let files = documents(f, &plan(f)).unwrap();
    for path in [
        f.layout.claude_settings(),
        f.layout.codex.join("hooks.json"),
        f.layout.plugin().join("hooks.json"),
    ] {
        let text = &files[&path];
        assert_eq!(text.matches(" guard").count(), 1, "{text}");
        assert!(
            text.contains(f.layout.executable.to_str().unwrap()),
            "{text}"
        );
    }
    f.entries.extend(
        files
            .into_iter()
            .map(|(path, body)| (path, Entry::File(body))),
    );
}
