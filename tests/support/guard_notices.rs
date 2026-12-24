use super::{PermissionsExt, command, fs, home};
use serde_json::{Value, json};

#[test]
fn setup_reports_bash_guard_failure_modes() {
    for (version, matcher, hook, version_notice, continue_notice) in [
        ("2.1.294", "Bash", "orch guard", true, true),
        ("unknown", "Read", "orch guard", true, false),
        ("2.1.295", "Bash", "orch guard", false, true),
        ("2.1.295", "Read", "orch guard", false, false),
        ("2.1.295", "Bash", "custom hook", false, false),
    ] {
        let hook = json!({"type":"command","command":hook,"onFailure":"continue"});
        let output = setup_output(version, matcher, &hook);
        assert_eq!(
            output.contains("requires Claude Code 2.1.295"),
            version_notice,
            "{output}"
        );
        assert_eq!(
            output.contains("Bash guard has onFailure: continue"),
            continue_notice,
            "{output}"
        );
    }
}

#[test]
fn setup_reports_guard_matchers_without_failure_policy() {
    let guard = json!({"type":"command","command":"orch guard"});
    let blocking = json!({"type":"command","command":"orch guard","onFailure":"block"});
    let unrelated = json!({"type":"command","command":"custom hook"});
    for (matcher, hook, expect_notice) in [
        ("^Bash$", &guard, true),
        ("*", &guard, true),
        ("Bash|Read", &guard, true),
        ("Bash", &guard, false),
        ("Read", &guard, false),
        ("Bash|Read", &blocking, false),
        ("Bash|Read", &unrelated, false),
    ] {
        let output = setup_output("2.1.295", matcher, hook);
        assert_eq!(
            output.contains("The Bash guard has no onFailure on a non-exact matcher"),
            expect_notice,
            "{matcher}: {hook}"
        );
    }
}

fn setup_output(version: &str, matcher: &str, hook: &Value) -> String {
    let temp = home();
    let root = temp.path();
    let claude = root.join("bin/claude");
    fs::write(&claude, format!("#!/bin/sh\nprintf '%s\\n' '{version}'\n")).unwrap();
    fs::set_permissions(claude, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        root.join(".claude/settings.json"),
        json!({"hooks":{"PreToolUse":[{
            "matcher":matcher,
            "hooks":[hook]
        }]}})
        .to_string(),
    )
    .unwrap();
    let result = command(root, "none").output().unwrap();
    assert!(result.status.success(), "{result:?}");
    String::from_utf8(result.stdout).unwrap()
}
