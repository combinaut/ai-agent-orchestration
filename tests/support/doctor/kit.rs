use super::*;

fn kit_doctor(home: &Path) -> Command {
    std::os::unix::fs::symlink(which::which("git").unwrap(), home.join("git")).unwrap();
    let mut cmd = doctor(home);
    cmd.env("ORCH_INSTALL_DIR", env!("CARGO_MANIFEST_DIR"));
    cmd
}

#[test]
fn broken_settings_leave_integrations_unknown() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    fs::create_dir(home.join(".orch")).unwrap();
    fs::write(home.join(".orch/settings.toml"), "[heavy_slots]\nmax = ").unwrap();
    let output = doctor(home).output().unwrap();
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    for name in [
        "Herdr Claude integration",
        "Herdr Codex integration",
        "Gemini rules",
        "Codex rules",
        "Guard hooks",
        "agy version",
    ] {
        assert_eq!(
            data["checks"][name]["message"], "unknown: fix settings first",
            "{name}"
        );
    }
}

#[test]
fn missing_kit_components_have_separate_findings() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let output = kit_doctor(home)
        .env("ORCH_PROVIDERS", "claude,codex")
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    let checks = data["checks"].as_object().unwrap();
    for expected in [
        "The Bash guard is off for Claude",
        "The Bash guard is off for Codex",
        "status line",
        "SessionStart",
        "PreToolUse AskUserQuestion orch claude-event",
        "PostToolUseFailure AskUserQuestion orch claude-event",
        "heavy-slot",
        "orch.rules",
        "skills/",
    ] {
        assert!(
            checks.values().any(|check| check["ok"] == false
                && check["message"].as_str().is_some_and(
                    |message| message.contains(expected) && message.contains("orch setup")
                )),
            "{expected}"
        );
    }
}

#[test]
fn session_start_hooks_have_distinct_findings() {
    let root = tempfile::tempdir().unwrap();
    let output = doctor(root.path()).output().unwrap();
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    let checks = &data["checks"];
    assert!(
        checks["Claude SessionStart"]["message"]
            .as_str()
            .unwrap()
            .contains("update hook")
    );
    assert!(
        checks["Claude SessionStart event"]["message"]
            .as_str()
            .unwrap()
            .contains("orch claude-event")
    );
}

#[test]
fn doctor_groups_missing_herdr_settings_and_plugins() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    fake(
        home,
        "herdr",
        r#"
case "$*" in
  --version) echo 'herdr 0.9.5';;
  'workspace list') echo server_not_running >&2; exit 1;;
  'plugin list') exit 0;;
  *) exit 1;;
esac"#,
    );
    let output = kit_doctor(home).env("ORCH_ENV", "herdr").output().unwrap();
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    for name in ["Herdr settings", "Herdr plugins", "Herdr sidebar font"] {
        assert_eq!(data["checks"][name]["ok"], false, "{name}");
    }
}

#[test]
fn missing_permissions_have_one_diagnostic() {
    let root = tempfile::tempdir().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    let output = cmd
        .env_clear()
        .env("HOME", root.path())
        .env("PATH", root.path())
        .arg("doctor")
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.matches("Claude permissions").count(), 1, "{text}");
}

#[test]
fn broken_claude_settings_are_reported() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    fs::create_dir(home.join(".claude")).unwrap();
    for (invalid, expected) in [
        ("{ broken", "settings.json"),
        (r#"{"hooks":{"PreToolUse":{}}}"#, "PreToolUse"),
        (r#"{"hooks":{"Stop":"x"}}"#, "Stop"),
    ] {
        fs::write(home.join(".claude/settings.json"), invalid).unwrap();
        let output = doctor(home).output().unwrap();
        let data: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(data["checks"]["Claude Bash guard"]["ok"], false);
        let message = data["checks"]["Claude Bash guard"]["message"]
            .as_str()
            .unwrap();
        assert!(
            message.contains(expected) && message.contains("Fix the file, then run orch setup."),
            "{message}"
        );
    }
}

#[test]
fn doctor_checks_planned_rules_and_gemini_guard() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let plugin = home.join(".gemini/config/plugins/ai-agent-orchestration");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(plugin.join("hooks.json"), "{}").unwrap();
    fs::create_dir_all(home.join(".claude/rules")).unwrap();
    fs::write(home.join(".claude/rules/personal.md"), "personal").unwrap();
    let output = kit_doctor(home)
        .env("ORCH_PROVIDERS", "claude,gemini")
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    for name in ["Claude rules", "Gemini guard"] {
        assert_eq!(data["checks"][name]["ok"], false, "{name}");
    }
    let rule = plugin.join("rules/claude-personal.md");
    assert_eq!(data["checks"][rule.to_str().unwrap()]["ok"], false);
}

#[test]
fn signed_out_github_needs_login() {
    let root = tempfile::tempdir().unwrap();
    fake(root.path(), "gh", "exit 1");
    let output = doctor(root.path()).output().unwrap();
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data["checks"]["GitHub sign-in"]["ok"], false);
}
