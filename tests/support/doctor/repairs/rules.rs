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
                message.contains("no kit rules") && message.contains("Replace the link"),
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
