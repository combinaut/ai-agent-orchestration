use super::{checks, fs, home, install, provider_checks};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::fs::symlink;

#[test]
fn unreadable_rules_do_not_block_update_checks() {
    let temp = home();
    let root = temp.path();
    install(root);
    let path = root.join(".codex/AGENTS.md");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let data = checks(root);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(
        !data["Install"]["message"]
            .as_str()
            .unwrap()
            .contains("Could not check for updates"),
        "{}",
        data["Install"]
    );
    assert!(
        data["Kit files"]["message"]
            .as_str()
            .unwrap()
            .contains("Fix the file, then run orch setup."),
        "{data}"
    );
    assert!(
        data["Kit files"]["message"]
            .as_str()
            .unwrap()
            .contains("AGENTS.md")
    );
    assert!(data["Codex rules"].is_null(), "{data}");
}

#[test]
fn claude_only_reports_refused_command_rules() {
    let temp = home();
    let root = temp.path();
    install(root);
    let path = root.join(".codex/rules/orch.rules");
    let rules = fs::read_to_string(&path).unwrap();
    fs::write(&path, rules.trim_end().rsplit_once('\n').unwrap().0).unwrap();
    let data = provider_checks(root, "claude");
    assert_eq!(data["Codex command rules"]["ok"], false, "{data}");
}

#[test]
fn doctor_checks_shared_instructions() {
    let temp = home();
    let root = temp.path();
    install(root);
    let codex = root.join(".codex/AGENTS.md");
    for target in [".claude/CLAUDE.md", ".claude/rules/personal.md"] {
        fs::remove_file(&codex).unwrap();
        let target = root.join(target);
        if !target.exists() {
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(&target, "personal").unwrap();
        }
        symlink(&target, &codex).unwrap();
        let data = checks(root);
        if target.ends_with("personal.md") {
            assert!(data["Codex rules"].is_null(), "{data}");
            let check = &data["Codex AGENTS.md"];
            assert_eq!(check["ok"], false, "{data}");
            let message = check["message"].as_str().unwrap();
            assert!(
                message.contains("without the current kit rules")
                    && message.contains("Replace the link"),
                "{message}"
            );
            continue;
        }
        assert!(data["Codex AGENTS.md"].is_null(), "{data}");
        assert_eq!(data["Codex rules"]["ok"], true, "{data}");
    }
}

#[test]
fn doctor_reports_invalid_agents_once() {
    let temp = home();
    let root = temp.path();
    install(root);
    let codex = root.join(".codex/AGENTS.md");
    let text = fs::read_to_string(&codex).unwrap();
    fs::write(&codex, text.replace("<!-- orchestration-rules:end -->", "")).unwrap();
    for dangling in [false, true] {
        if dangling {
            fs::remove_file(&codex).unwrap();
            symlink("missing", &codex).unwrap();
        }
        let data = checks(root);
        assert_eq!(data["Codex AGENTS.md"]["ok"], false, "{data}");
        assert!(data["Codex rules"].is_null(), "{data}");
    }
}

#[test]
fn update_checks_enabled_gemini_guard() {
    let temp = home();
    let root = temp.path();
    install(root);
    let hooks = root.join(".gemini/config/plugins/ai-agent-orchestration/hooks.json");
    fs::create_dir_all(hooks.parent().unwrap()).unwrap();
    fs::write(&hooks, "{}").unwrap();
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
    assert!(
        fs::read_to_string(hooks)
            .unwrap()
            .contains("orch guard --agy")
    );
}

#[test]
fn chrome_host_is_registered_on_first_setup() {
    let temp = home();
    let root = temp.path();
    let profile = if cfg!(target_os = "macos") {
        root.join("Library/Application Support/Google/Chrome")
    } else {
        root.join(".config/google-chrome")
    };
    fs::create_dir_all(&profile).unwrap();
    install(root);
    let launcher = root.join(".orch/state/pr-tabs/pr-tabs-host");
    let manifest = profile.join("NativeMessagingHosts/orch.pr_tabs.json");
    assert!(
        root.join(".claude/chrome-pr-tabs/pr-tabs-host")
            .is_symlink()
    );
    for file in [launcher, manifest] {
        check_host_repair(root, &file);
    }
}

fn check_host_repair(root: &std::path::Path, file: &std::path::Path) {
    for missing in [true, false] {
        if missing {
            fs::remove_file(file).unwrap();
        } else {
            fs::write(file, "{}").unwrap();
        }
        let data = checks(root);
        assert_eq!(data["Chrome PR tabs host"]["ok"], false, "{data}");
        install(root);
        assert!(checks(root)["Chrome PR tabs host"].is_null());
    }
}
