use super::super::{install_env, integrations::HERDR};
use super::{Path, fs, home, uninstall};

const MANAGER: &str = r#"#!/bin/sh
case "$1" in
 print) test -f "$HOME/bin/${2##*/}";;
 bootstrap) file=${3##*/}; : > "$HOME/bin/${file%.plist}";;
 bootout) /bin/rm "$HOME/bin/${2##*/}";;
 --user) case "$2" in
    is-active) test -f "$HOME/bin/$4";;
    enable) : > "$HOME/bin/${4##*/}";;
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
    for manager in ["launchctl", "systemctl"] {
        fs::write(root.join("bin").join(manager), MANAGER).unwrap();
    }
    fs::write(root.join("bin/herdr"), HERDR).unwrap();
    seed(root, ".claude/.orch-links", b"");
    seed(
        root,
        ".claude/orchestration.toml",
        b"[watchers]\nservice=true\n[herdr]\nbin='/bin/herdr'\nsocket='/sock'\n[pr]\nauthor='me'\n",
    );
    let (unit, font) = legacy_files(root);
    let agy = ".gemini/config/plugins/ai-agent-orchestration/hooks.json";
    seed(root, agy, br#"{"ai-agent-orchestration-guard-bash":{}}"#);
    install_env(root, "herdr");
    let job = root.join(if cfg!(target_os = "macos") {
        "bin/orch.coord-watcher-context"
    } else {
        "bin/orch.coord-watcher-context.service"
    });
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
