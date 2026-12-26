use super::{fs, home, install, provider_checks};

#[test]
fn update_refreshes_bare_gemini_guard_once() {
    let temp = home();
    let root = temp.path();
    install(root);
    let hooks = root.join(".gemini/config/plugins/ai-agent-orchestration/hooks.json");
    fs::create_dir_all(hooks.parent().unwrap()).unwrap();
    let current = fs::read_to_string(&hooks).unwrap();
    let exe = root.canonicalize().unwrap().join(".local/bin/orch");
    let bare = current.replace(&format!("{} guard", exe.display()), "orch guard");
    assert_ne!(bare, current);
    fs::write(&hooks, bare).unwrap();
    let data = provider_checks(root, "claude,codex,gemini");
    assert_eq!(data["Gemini guard"]["ok"], false, "{data}");
    for action in ["check", "apply"] {
        let mut cmd = super::Command::new(root.join(".local/bin/orch"));
        let out = super::setup_command::configure(&mut cmd, root, "none")
            .env("ORCH_WATCHERS_SERVICE", "0")
            .env("ORCH_PROVIDERS", "claude,codex,gemini")
            .args(["update", action])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(
            !String::from_utf8_lossy(&out.stdout).contains("up to date"),
            "{out:?}"
        );
    }
    assert_eq!(fs::read_to_string(hooks).unwrap(), current);
    assert!(provider_checks(root, "claude,codex,gemini")["Gemini guard"].is_null());
}

pub(super) fn check_launchers(root: &std::path::Path, stable: &std::path::Path) {
    for name in [
        ".claude/settings.json",
        ".codex/hooks.json",
        ".gemini/config/plugins/ai-agent-orchestration/hooks.json",
    ] {
        let hooks = fs::read_to_string(root.join(name)).unwrap();
        assert!(
            hooks.contains(&format!("{} guard", stable.display())),
            "{name}: {hooks}"
        );
    }
}

#[test]
fn unlinked_cellar_binary_cannot_register_versioned_hooks() {
    let temp = home();
    let root = temp.path();
    let exe = root.join("Cellar/orch/1/bin/orch");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_orch"), &exe).unwrap();
    let out = super::setup_command::configure(&mut super::Command::new(exe), root, "none")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .arg("setup")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("Homebrew launcher"),
        "{out:?}"
    );
    assert!(!root.join(".codex/hooks.json").exists());
}

#[test]
fn claude_hook_switch_is_reported_without_repair() {
    let temp = home();
    let root = temp.path();
    install(root);
    let path = root.join(".claude/settings.json");
    let mut settings: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    settings["disableAllHooks"] = true.into();
    let bytes = serde_json::to_vec(&settings).unwrap();
    fs::write(&path, &bytes).unwrap();
    let data = super::checks(root);
    let guard = &data["Guard hooks"];
    assert_eq!(guard["ok"], false, "{guard}");
    assert!(
        guard["message"]
            .as_str()
            .unwrap()
            .contains("disableAllHooks")
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn missing_setup_records_are_reported() {
    let temp = home();
    let root = temp.path();
    install(root);
    fs::remove_dir_all(root.join(".orch/setup")).unwrap();
    assert_eq!(super::checks(root)["Kit links"]["ok"], false);
}

#[test]
fn disabled_codex_hooks_stop_the_guard() {
    let temp = home();
    let root = temp.path();
    install(root);
    fs::write(
        root.join(".codex/config.toml"),
        "[features]\nhooks = false\n",
    )
    .unwrap();
    let data = super::checks(root);
    assert_eq!(data["Guard hooks"]["ok"], false);
    assert!(
        data["Guard hooks"]["message"]
            .as_str()
            .unwrap()
            .contains("Codex")
    );
}

#[test]
fn installed_copy_reports_broken_settings_once() {
    let temp = home();
    let root = temp.path();
    install(root);
    fs::write(root.join(".orch/settings.toml"), "[").unwrap();
    let data = super::checks(root);
    assert_eq!(data["Install"]["message"], "unknown: fix settings first");
}

#[test]
fn old_herdr_has_one_version_warning() {
    let temp = home();
    let root = temp.path();
    install(root);
    fs::write(root.join("bin/herdr"), "#!/bin/sh\necho 'herdr 0.8.0'\n").unwrap();
    super::checks(root);
    let mut cmd = super::Command::new(root.join(".local/bin/orch-doctor"));
    let out = super::setup_command::configure(&mut cmd, root, "herdr")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.matches("Setup needs 0.9").count(), 1, "{text}");
}
