use super::super::{install_env, integrations::HERDR};
use super::{Path, fs, home, uninstall};

const MANAGER: &str = r#"#!/bin/sh
case "$1" in
 print) test -f "$HOME/bin/${2##*/}";;
 bootstrap) file=${3##*/}; : > "$HOME/bin/${file%.plist}";;
 bootout) /bin/rm "$HOME/bin/${2##*/}";;
 --user) case "$2" in
    is-active) test -f "$HOME/bin/$4";;
    enable) : > "$HOME/bin/${4##*/}"
        /bin/mkdir -p "$HOME/.config/systemd/user"
        /bin/ln -sf "$4" "$HOME/.config/systemd/user/${4##*/}";;
    disable) /bin/rm -f "$HOME/bin/$4";;
 esac;;
esac
"#;

fn seed(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn upgrade_uninstalls_watcher_services_and_integrations() {
    let tmp = home();
    let root = &tmp.path().canonicalize().unwrap();
    configure_watchers(root);
    seed(root, ".claude/.orch-links", b"");
    let (unit, font) = legacy_files(root);
    let agy = ".gemini/config/plugins/ai-agent-orchestration/hooks.json";
    seed(root, agy, br#"{"ai-agent-orchestration-guard-bash":{}}"#);
    install_env(root, "herdr");
    let job = context_job(root);
    assert!(job.is_file());
    let result = uninstall(root, &["--yes"], "");
    assert!(!job.exists(), "{result}");
    for path in [
        unit,
        font,
        agy,
        "Library/LaunchAgents/orch.coord-watcher-context.plist",
    ] {
        assert!(!root.join(path).exists(), "{path}: {result}");
    }
    assert!(result.contains("Uninstalled orch."), "{result}");
}

fn legacy_files(root: &Path) -> (&'static str, &'static str) {
    seed(root, ".claude/.orch-links", b"");
    let (unit, font) = if cfg!(target_os = "macos") {
        seed(
            root,
            "Library/LaunchAgents/orch.coord-watcher-context.plist",
            b"old",
        );
        (
            ".claude/coordinator/watchers/service/macos/orch.coord-watcher-context.plist",
            "Library/Fonts/HerdrSidebarIcons-Regular.ttf",
        )
    } else {
        (
            ".claude/coordinator/watchers/service/linux/orch.coord-watcher-context.service",
            ".local/share/fonts/HerdrSidebarIcons-Regular.ttf",
        )
    };
    seed(root, unit, b"old");
    seed(
        root,
        font,
        &fs::read("env/herdr/agents-plugin/font/HerdrSidebarIcons-Regular.ttf").unwrap(),
    );
    (unit, font)
}

#[test]
fn uninstall_reports_no_kept_services_after_watchers_disabled() {
    let tmp = home();
    let root = &tmp.path().canonicalize().unwrap();
    configure_watchers(root);
    install_env(root, "herdr");
    let job = context_job(root);
    assert!(job.is_file());
    let off = super::super::command(root, "herdr")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .output()
        .unwrap();
    assert!(off.status.success(), "{off:?}");
    assert!(!job.exists());
    let result = uninstall(root, &["--yes"], "");
    assert!(result.contains("Uninstalled orch."), "{result}");
}

fn configure_watchers(root: &Path) {
    for manager in ["launchctl", "systemctl"] {
        fs::write(root.join("bin").join(manager), MANAGER).unwrap();
    }
    fs::write(root.join("bin/herdr"), HERDR).unwrap();
    seed(
        root,
        ".claude/orchestration.toml",
        b"[watchers]\nservice=true\n[herdr]\nbin='/bin/herdr'\nsocket='/sock'\n[pr]\nauthor='me'\n",
    );
}

fn context_job(root: &Path) -> std::path::PathBuf {
    root.join(if cfg!(target_os = "macos") {
        "bin/orch.coord-watcher-context"
    } else {
        "bin/orch.coord-watcher-context.service"
    })
}

#[test]
fn upgrade_uninstalls_generated_rule_and_keeps_source() {
    let tmp = home();
    let root = &tmp.path().canonicalize().unwrap();
    seed(root, ".claude/.orch-links", b"");
    let source = ".claude/rules/mine.md";
    seed(root, source, b"personal");
    let rule = ".gemini/config/plugins/ai-agent-orchestration/rules/claude-mine.md";
    let body = format!(
        "---\ntrigger: always_on\n---\n@[mine.md]({})\n",
        root.join(source).display()
    );
    seed(root, rule, body.as_bytes());
    super::install(root);
    assert_eq!(fs::read_to_string(root.join(rule)).unwrap(), body);
    let result = uninstall(root, &["--yes"], "");
    assert!(!root.join(rule).exists(), "{result}");
    assert_eq!(fs::read(root.join(source)).unwrap(), b"personal");
}

#[cfg(target_os = "macos")]
#[test]
fn restore_reloads_running_watchers_from_the_original_plist() {
    let tmp = home();
    let root = &tmp.path().canonicalize().unwrap();
    configure_watchers(root);
    let (unit, _) = legacy_files(root);
    let job = context_job(root);
    fs::write(&job, "").unwrap();
    let script = ".claude/ai-agent-orchestration/hooks/guard-bash.py";
    seed(root, script, b"old");
    let link = root.join(".claude/hooks/guard-bash.py");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(root.join(script), &link).unwrap();
    seed(
        root,
        ".claude/.orch-links",
        format!("{}\n", link.display()).as_bytes(),
    );
    install_env(root, "herdr");
    let result = uninstall(root, &["--yes", "--restore-legacy"], "");
    assert!(result.contains("Restored the old kit"), "{result}");
    assert_eq!(fs::read(root.join(unit)).unwrap(), b"old");
    assert_eq!(
        fs::read(root.join("Library/LaunchAgents/orch.coord-watcher-context.plist")).unwrap(),
        b"old"
    );
    assert!(job.is_file());
}
