use super::{Value, doctor, fake, fs};
use std::os::unix::fs::symlink;

#[test]
fn claude_distributions() {
    for (path, updater) in [
        (".local/share/claude/versions/1.2.3", "claude"),
        (
            ".local/share/claude/versions/bundles/1.2.3@abc/claude.app/Contents/MacOS/claude",
            "claude",
        ),
        ("Caskroom/claude-code/1.2.3/claude", "brew"),
        ("Cellar/claude-code/1.2.3/bin/claude", "brew"),
        ("node_modules/@anthropic-ai/claude-code/cli.js", "npm"),
        (".local/share/claude/versions-old/1.2.3", ""),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        distribution(home, path, updater);
        let out = doctor(home).arg("--advisor").output().unwrap();
        let data: Value = serde_json::from_slice(&out.stdout).unwrap();
        let check = &data["checks"]["claude version"];
        if updater.is_empty() {
            assert_eq!(check["command"], serde_json::json!([]));
            continue;
        }
        assert_eq!(
            check["command"][0],
            home.join(updater).to_str().unwrap(),
            "{path}: {check}"
        );
        assert_eq!(check["message"], "1.2.3 → 1.2.4.");
    }
}

#[test]
fn mise_shim_reports_bundle_path() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let bundle = ".local/share/claude/versions/bundles/1.2.3@abc/claude.app/Contents/MacOS/claude";
    fs::create_dir_all(home.join(bundle).parent().unwrap()).unwrap();
    fake(home, bundle, "echo 1.2.3");
    let shim = home.join("mise/shims");
    fs::create_dir_all(&shim).unwrap();
    fake(
        &shim,
        "claude",
        &format!(
            r#"case "$*" in
    --version) echo 1.2.3;;
    "--safe-mode doctor") echo "Path: $HOME/{bundle}";;
    esac"#
        ),
    );
    fake(&shim, "curl", "echo 1.2.3");
    let out = doctor(home)
        .env("PATH", &shim)
        .arg("--advisor")
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["checks"]["claude version"]["ok"], true, "{data}");
}

fn distribution(home: &std::path::Path, path: &str, updater: &str) {
    let exe = home.join(path);
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fake(home, path, "echo '1.2.3 (Claude Code)'");
    symlink(&exe, home.join("claude")).unwrap();
    fake(home, "brew", r#"echo "$HOME""#);
    fake(home, "npm", r#"echo "$HOME/node_modules""#);
    if updater == "npm" {
        fs::write(
            exe.with_file_name("package.json"),
            r#"{"name":"@anthropic-ai/claude-code"}"#,
        )
        .unwrap();
    }
    fake(
        home,
        "curl",
        r#"case "$*" in
        *downloads.claude.ai*) echo 1.2.4;;
        *) echo '{"version":"1.2.4","versions":{"stable":"1.2.4"}}';;
        esac"#,
    );
}

#[test]
fn missing_tools_have_one_install_hint_each() {
    let home = tempfile::tempdir().unwrap();
    fake(home.path(), "launchctl", "exit 1");
    let output = doctor(home.path())
        .env("ORCH_PROVIDERS", "claude,pi,gemini")
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    let checks = data["checks"].as_object().unwrap();
    for name in ["pi", "gemini"] {
        let lines: Vec<_> = checks
            .iter()
            .filter(|(key, _)| key.starts_with(name) || name == "gemini" && key.starts_with("agy"))
            .collect();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].1["message"]
                .as_str()
                .unwrap()
                .to_lowercase()
                .contains("not installed")
        );
    }
}

#[test]
fn broken_settings_respect_disabled_watchers() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    fs::create_dir(home.join(".orch")).unwrap();
    fs::write(home.join(".orch/settings.toml"), "legacy.extra_pattern='x'").unwrap();
    let out = doctor(home).output().unwrap();
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["checks"]["Watchers"]["ok"], true);
}
