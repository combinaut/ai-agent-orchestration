use super::*;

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
    let output = doctor(home)
        .env("ORCH_INSTALL_DIR", env!("CARGO_MANIFEST_DIR"))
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
