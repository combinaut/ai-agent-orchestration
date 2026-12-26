//! Runs setup with temporary homes and isolated service managers.
use std::{collections::BTreeMap, fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn home() -> setup_fixture::Home {
    let temp = setup_fixture::Home::new();
    let root = temp.path();
    fs::create_dir(root.join("bin")).unwrap();
    for name in ["launchctl", "systemctl", "herdr", "gh", "claude"] {
        let stub = root.join("bin").join(name);
        let fixture = match name {
            "launchctl" | "systemctl" => integrations::DEFAULT_MANAGER,
            _ => "#!/bin/sh\nexit 1\n",
        };
        fs::write(&stub, fixture).unwrap();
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
    setup_fixture::create(root);
    temp
}

fn install(root: &Path) {
    install_env(root, "none");
}
fn install_env(root: &Path, adapter: &str) -> String {
    let result = command(root, adapter).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8_lossy(&result.stdout);
    integrations::assert_hints(&output, adapter);
    for line in output.lines().filter(|line| line.starts_with("backed up ")) {
        let (_, dest) = line.split_once(" -> ").unwrap();
        assert!(Path::new(dest).exists(), "{line}");
    }
    assert!(output.contains("Done:"));
    assert_eq!(output.matches("@step done ").count(), 5);
    assert!(!output.contains("@step failed"));
    output.into_owned()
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
        if matches!(rel.as_ref(), "bin" | ".orch/releases") {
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
    install(root);
    assert!(path.is_symlink());
    let text = fs::read_to_string(&actual).unwrap();
    assert!(text.contains("orch guard"));
    let stamp = fs::read_dir(root.join(".orch/setup/backups"))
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
fn plain_install_is_repeatable_and_repairs_links() {
    let new = home();
    install(new.path());
    let actual = tree(new.path());
    install(new.path());
    assert_eq!(actual, tree(new.path()));
    fs::remove_file(new.path().join(".local/bin/orch-signal")).unwrap();
    fs::remove_file(new.path().join(".claude/heavy-slots")).unwrap();
    install(new.path());
    assert_eq!(actual, tree(new.path()));
}

#[path = "support/bootstrap.rs"]
mod bootstrap;
#[path = "support/config.rs"]
mod config;
#[path = "support/guard_notices.rs"]
mod guard_notices;
#[path = "support/installed.rs"]
mod installed;
#[path = "support/integrations.rs"]
mod integrations;
#[path = "support/plan.rs"]
mod plan;
#[path = "support/radar.rs"]
mod radar;
#[path = "support/relocation.rs"]
mod relocation;
#[path = "support/doctor/repairs.rs"]
mod repairs;
#[path = "support/resume.rs"]
mod resume;
#[path = "support/runtime.rs"]
mod runtime;
#[path = "support/services.rs"]
mod services;
#[path = "support/setup_fixture.rs"]
mod setup_fixture;
#[path = "support/terminal.rs"]
mod terminal;

#[path = "support/uninstall.rs"]
mod uninstall;
#[path = "support/update.rs"]
mod update;
#[path = "support/wizard.rs"]
mod wizard;
#[path = "support/wording.rs"]
mod wording;

#[path = "support/setup_command.rs"]
mod setup_command;
use setup_command::command;

#[path = "support/service_home.rs"]
mod service_home;

#[test]
fn retry_refreshes_an_older_install_without_a_record() {
    let temp = home();
    let root = temp.path();
    let exe = root.join(".local/bin/orch");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_orch"), &exe).unwrap();
    let curl = root.join("bin/curl");
    fs::write(
        &curl,
        format!(
            "#!/bin/sh\necho '{{\"tag_name\":\"v{}\"}}'\n",
            env!("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let old = root.join(".orch/releases/1.0.0/skills/example");
    fs::create_dir_all(&old).unwrap();
    let link = root.join(".claude/skills/example");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(old, &link).unwrap();
    let manifest = root.join(".orch/setup/links");
    fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    fs::write(manifest, format!("{}\n", link.display())).unwrap();
    let mut cmd = Command::new(exe);
    let output = setup_command::configure(&mut cmd, root, "none")
        .args(["update", "apply"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("Updated"));
    assert!(!root.join(".orch/state/update.refresh").exists());
}
