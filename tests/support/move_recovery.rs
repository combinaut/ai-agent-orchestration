use super::*;

#[test]
fn offline_uninstall_reports_plugins() {
    let tmp = home();
    let root = tmp.path();
    let fake = root.join("bin/herdr");
    fs::write(&fake, crate::integrations::HERDR).unwrap();
    run(command(root, "setup").env("ORCH_ENV", "herdr"));
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(".orch/setup/install.json")).unwrap()).unwrap();
    let src = record["plugins"]["combinaut.todo"].as_str().unwrap();
    let script = format!(
        r#"#!/bin/sh
if test "$2" = list; then
    echo '- combinaut.todo [local:{src}]'
else
    echo server_not_running >&2
    exit 1
fi
"#
    );
    fs::write(fake, script).unwrap();
    let output = remove(root);
    assert!(
        output.contains("Kept")
            && output.contains("Start Herdr and run: for id in combinaut.todo; do herdr plugin unlink \"$id\"; done")
            && !output.contains("server_not_running"),
        "{output}"
    );
    assert!(!root.join(".local/bin/heavy-slot").is_symlink());
    assert!(
        !fs::read_to_string(root.join(".claude/settings.json"))
            .unwrap()
            .contains("orch guard")
    );
}

#[test]
fn failed_upgrade_explains_recovery() {
    let tmp = home();
    let root = tmp.path();
    fs::write(root.join(".claude/orchestration.toml"), "pr.author='mine'").unwrap();
    let skills = root.join(".agents/skills");
    fs::create_dir_all(&skills).unwrap();
    fs::set_permissions(&skills, fs::Permissions::from_mode(0o500)).unwrap();
    let job = watcher(root);
    let out = command(root, "setup").output().unwrap();
    fs::set_permissions(&skills, fs::Permissions::from_mode(0o700)).unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && job.exists(), "{text}");
    assert!(
        text.contains("watchers") && text.contains("orch setup") && text.contains("backups"),
        "{text}"
    );
    install(root);
}

fn watcher(root: &Path) -> std::path::PathBuf {
    if cfg!(target_os = "linux") {
        fs::write(
            root.join("bin/systemctl"),
            r#"#!/bin/sh
job="$HOME/bin/orch.coord-watcher-context"
case "$2" in
 is-active) test -f "$job";;
 stop|disable) /bin/rm -f "$job";;
 restart) : > "$job";;
esac
"#,
        )
        .unwrap();
    }
    let service = if cfg!(target_os = "macos") {
        "Library/LaunchAgents/orch.coord-watcher-context.plist"
    } else {
        ".config/systemd/user/orch.coord-watcher-context.service"
    };
    let path = root.join(service);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "old").unwrap();
    let job = root.join("bin/orch.coord-watcher-context");
    fs::write(&job, "active").unwrap();
    job
}

#[test]
fn failure_after_activation_reports_stopped_watchers() {
    let tmp = home();
    let root = tmp.path();
    fs::write(root.join(".claude/orchestration.toml"), "pr.author='mine'").unwrap();
    watcher(root);
    let text = plugin_failure(root);
    assert!(
        text.contains("migration is complete")
            && text.contains("watchers are off")
            && text.contains("orch setup"),
        "{text}"
    );
    install(root);
}

#[test]
fn first_install_skips_migration_advice() {
    let temp = home();
    let root = temp.path();
    let text = plugin_failure(root);
    assert!(
        text.contains("Completed changes remain in place.") && !text.contains("migration"),
        "{text}"
    );
}

#[test]
fn uninstall_help_explains_where_current_work_goes() {
    let temp = home();
    let help = run(command(temp.path(), "uninstall").arg("--help"));
    assert!(help.contains("save current work separately"), "{help}");
}

fn plugin_failure(root: &Path) -> String {
    let fake = crate::integrations::HERDR.replace(
        "case \"$*\" in",
        "case \"$*\" in\n  'plugin link '*) exit 1;;",
    );
    fs::write(root.join("bin/herdr"), fake).unwrap();
    let out = command(root, "setup")
        .env("ORCH_ENV", "herdr")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{text}");
    text.into_owned()
}
