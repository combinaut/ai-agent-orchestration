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
