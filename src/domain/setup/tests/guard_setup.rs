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
    let command = "ORCH_CONFIG=/example.env LANG=C orch guard";
    let settings =
        json!({"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"command":command}]}]}});
    f.entries
        .insert(path.clone(), Entry::File(settings.to_string()));
    let files = documents(&f, &plan(&f)).unwrap();
    assert!(files[&path].contains(command));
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
