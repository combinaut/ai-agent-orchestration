//! Runs both installers with temporary homes and isolated service managers.
use std::{collections::BTreeMap, fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use tempfile::TempDir;

fn home() -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("bin")).unwrap();
    for name in ["launchctl", "systemctl", "herdr", "gh"] {
        let stub = root.join("bin").join(name);
        fs::write(&stub, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::create_dir(root.join(".claude")).unwrap();
    for (name, text) in [
        ("CLAUDE.md", "personal\n"),
        ("settings.json", r#"{"extra":1}"#),
        ("orch-signal", "original"),
    ] {
        fs::write(root.join(".claude").join(name), text).unwrap();
    }
    temp
}

fn install(root: &Path, legacy: bool) {
    install_env(root, legacy, "none");
}
fn install_env(root: &Path, legacy: bool, adapter: &str) {
    let mut command = if legacy {
        Command::new("/bin/bash")
    } else {
        Command::new(env!("CARGO_BIN_EXE_orch"))
    };
    let result = command
        .arg(if legacy { "install.sh" } else { "setup" })
        .env_clear()
        .env("HOME", root)
        .env("CI", "true")
        .env("ORCH_ENV", adapter)
        .env(
            "PATH",
            format!(
                "{}/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
                root.display()
            ),
        )
        .env("ORCH_REPO_URL", env!("CARGO_MANIFEST_DIR"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("Done:"));
}

fn contents(path: &Path, home: &Path) -> String {
    let norm = |s: &str| s.replace(home.to_str().unwrap(), "HOME");
    if path.is_symlink() {
        return format!(
            "link {}",
            norm(&fs::read_link(path).unwrap().to_string_lossy())
        );
    }
    if path.is_dir() {
        return "dir".into();
    }
    let text = norm(&fs::read_to_string(path).unwrap());
    if path.ends_with(".orch-links") {
        let mut lines: Vec<_> = text.lines().collect();
        lines.sort_unstable();
        return lines.join("\n");
    }
    if path.extension().is_some_and(|s| s == "json") {
        return serde_json::from_str::<serde_json::Value>(&text)
            .unwrap()
            .to_string();
    }
    text
}

fn tree(root: &Path) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    let stamp = regex::Regex::new("backups/[0-9]{14}").unwrap();
    while let Some(dir) = dirs.pop() {
        collect(&dir, root, &stamp, &mut dirs, &mut result);
    }
    result
}

fn collect(
    dir: &Path,
    root: &Path,
    stamp: &regex::Regex,
    dirs: &mut Vec<std::path::PathBuf>,
    result: &mut BTreeMap<String, String>,
) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let rel = path.strip_prefix(root).unwrap().to_string_lossy();
        if matches!(rel.as_ref(), "bin" | ".claude/ai-agent-orchestration") {
            continue;
        }
        if !path.is_symlink() && path.is_dir() {
            dirs.push(path.clone());
        }
        result.insert(
            stamp.replace(&rel, "backups/DATE").into_owned(),
            contents(&path, root),
        );
    }
}

#[test]
fn plain_install_matches_shell_and_repairs_links() {
    let old = home();
    let new = home();
    install(old.path(), true);
    install(new.path(), false);
    let expected = tree(old.path());
    let actual = tree(new.path());
    for key in expected.keys().chain(actual.keys()) {
        assert_eq!(expected.get(key), actual.get(key), "{key}");
    }
    fs::remove_file(new.path().join(".local/bin/orch-signal")).unwrap();
    install(new.path(), false);
    assert_eq!(actual, tree(new.path()));
}

#[path = "support/integrations.rs"]
mod integrations;
#[path = "support/terminal.rs"]
mod terminal;
#[path = "support/wizard.rs"]
mod wizard;
