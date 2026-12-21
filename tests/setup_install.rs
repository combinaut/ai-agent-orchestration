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
        ("statusline-command.sh", "original"),
    ] {
        fs::write(root.join(".claude").join(name), text).unwrap();
    }
    temp
}

fn install(root: &Path, legacy: bool) {
    install_env(root, legacy, "none");
}
fn command(root: &Path, legacy: bool, adapter: &str) -> Command {
    let mut command = if legacy {
        Command::new("/bin/bash")
    } else {
        Command::new(env!("CARGO_BIN_EXE_orch"))
    };
    command
        .arg(if legacy { "install.sh" } else { "setup" })
        .env_clear()
        .env("HOME", root)
        .env("CI", "true")
        .env("ORCH_INSTALL_PROGRESS", "1")
        .env("ORCH_ENV", adapter)
        .env(
            "PATH",
            format!(
                "{}/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
                root.display()
            ),
        )
        .env("ORCH_REPO_URL", env!("CARGO_MANIFEST_DIR"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    command
}
fn install_env(root: &Path, legacy: bool, adapter: &str) -> String {
    let result = command(root, legacy, adapter).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8_lossy(&result.stdout);
    integrations::assert_hints(&output, adapter, legacy);
    for line in output.lines().filter(|line| line.starts_with("backed up ")) {
        let (_, dest) = line.split_once(" -> ").unwrap();
        assert!(Path::new(dest).exists(), "{line}");
    }
    assert!(output.contains("Done:"));
    assert_eq!(output.matches("@step done ").count(), 5);
    assert!(!output.contains("@step failed"));
    output
        .lines()
        .find(|line| line.starts_with("Done:"))
        .unwrap()
        .to_owned()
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
fn linked_settings_keep_their_target_and_backup() {
    let temp = home();
    let root = temp.path();
    let path = root.join(".claude/settings.json");
    let actual = root.join("custom.json");
    fs::rename(&path, &actual).unwrap();
    std::os::unix::fs::symlink(&actual, &path).unwrap();
    install(root, false);
    assert!(path.is_symlink());
    let text = fs::read_to_string(&actual).unwrap();
    assert!(text.contains("guard-bash.py"));
    let stamp = fs::read_dir(root.join(".claude/backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        fs::read_to_string(stamp.join("settings.json")).unwrap(),
        r#"{"extra":1}"#
    );
}

#[test]
fn plain_install_matches_shell_and_repairs_links() {
    let old = home();
    let new = home();
    assert_eq!(
        install_env(old.path(), true, "none"),
        install_env(new.path(), false, "none")
    );
    assert_eq!(
        install_env(old.path(), true, "none"),
        install_env(new.path(), false, "none")
    );
    let mut expected = tree(old.path());
    let config = expected.get_mut(".claude/settings.json").unwrap();
    *config = config.replace(
        "bash ~/.claude/hooks/orch-update-check.sh",
        "orch update hook",
    );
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
#[path = "support/doctor/repairs.rs"]
mod repairs;
#[path = "support/terminal.rs"]
mod terminal;
#[path = "support/update.rs"]
mod update;
#[path = "support/wizard.rs"]
mod wizard;
