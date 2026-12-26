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
