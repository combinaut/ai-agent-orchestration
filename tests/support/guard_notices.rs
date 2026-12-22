use super::{Path, PermissionsExt, command, fs, home};
use serde_json::json;

#[test]
fn setup_reports_bash_guard_failure_modes() {
    for (version, matcher, hook, version_notice, continue_notice) in [
        ("2.1.294", "Bash", "orch guard", true, true),
        ("unknown", "Read", "orch guard", true, false),
        ("2.1.295", "Bash", "orch guard", false, true),
        ("2.1.295", "Read", "orch guard", false, false),
        ("2.1.295", "Bash", "custom hook", false, false),
    ] {
        let temp = home();
        let root = temp.path();
        write_fixture(root, version, matcher, hook);
        let result = command(root, "none").output().unwrap();
        assert!(result.status.success(), "{result:?}");
        let output = String::from_utf8(result.stdout).unwrap();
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

fn write_fixture(root: &Path, version: &str, matcher: &str, hook: &str) {
    let claude = root.join("bin/claude");
    fs::write(&claude, format!("#!/bin/sh\nprintf '%s\\n' '{version}'\n")).unwrap();
    fs::set_permissions(claude, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        root.join(".claude/settings.json"),
        json!({"hooks":{"PreToolUse":[{
            "matcher":matcher,
            "hooks":[{"type":"command","command":hook,"onFailure":"continue"}]
        }]}})
        .to_string(),
    )
    .unwrap();
}
