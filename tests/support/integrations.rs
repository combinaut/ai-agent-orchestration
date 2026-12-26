use super::{fs, home, install_env};

pub(super) const HERDR: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/bin/plugins"
case "$*" in
  --version) echo 'herdr 0.9.5';;
  'server reload-config') exit 1;;
  'workspace list') echo server_not_running >&2; exit 1;;
esac
exit 0
"#;
pub(super) const MANAGER: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/bin/services"
case "$*" in
  print*|*is-active*|*is-enabled*) exit 1;;
esac
exit 0
"#;

pub(super) const DEFAULT_MANAGER: &str = r#"#!/bin/sh
case "$1" in
    print) test -f "$HOME/bin/${2##*/}";;
    bootstrap) file=${3##*/}; /usr/bin/touch "$HOME/bin/${file%.plist}";;
    bootout) /bin/rm -f "$HOME/bin/${2##*/}";;
    --user)
        units="$HOME/.config/systemd/user"
        case "$2" in
            is-active) test -e "$units/$4";;
            enable|link) /bin/mkdir -p "$units"; /bin/ln -sf "${4:-$3}" "$units/";;
            disable) /bin/rm -f "$units/$4";;
        esac;;
esac
"#;

#[test]
fn offline_plugins_font_keys_and_services() {
    let temp = home();
    let root = temp.path();
    fs::write(root.join("bin/herdr"), HERDR).unwrap();
    for manager in ["launchctl", "systemctl"] {
        fs::write(root.join("bin").join(manager), MANAGER).unwrap();
    }
    fs::write(
        root.join(".claude/orchestration.toml"),
        "[herdr]\nbin='/bin/herdr'\nsocket='/a&b'\n[pr]\nauthor='me'\n",
    )
    .unwrap();
    let output = install_env(root, "herdr");
    assert!(!output.contains("Run herdr server reload-config"));
    assert!(output.contains("Setup installs watcher services by default"));
    check_integrations(root);
}

fn check_integrations(root: &std::path::Path) {
    let plugins = fs::read_to_string(root.join("bin/plugins")).unwrap();
    assert_eq!(plugins.matches("plugin link ").count(), 6);
    assert!(!plugins.contains("action invoke"));
    assert!(!plugins.contains("server reload-config"));
    let keys = fs::read_to_string(root.join(".config/herdr/config.toml")).unwrap();
    assert_eq!(keys.matches("[[keys.command]]").count(), 3);
    let mac = cfg!(target_os = "macos");
    let fonts = if mac {
        "Library/Fonts"
    } else {
        ".local/share/fonts"
    };
    let font = "HerdrSidebarIcons-Regular.ttf";
    assert_eq!(
        fs::read(root.join(fonts).join(font)).unwrap(),
        fs::read(std::path::Path::new("env/herdr/agents-plugin/font").join(font)).unwrap()
    );
    check_services(root, mac);
}
fn check_services(root: &std::path::Path, mac: bool) {
    let calls = fs::read_to_string(root.join("bin/services")).unwrap();
    assert!(calls.contains(if mac {
        "bootstrap gui/"
    } else {
        "enable --now"
    }));
    let dir = root.join(".claude/coordinator/watchers");
    let unit = if mac {
        "service/macos/orch.coord-watcher-context.plist"
    } else {
        "service/linux/orch.coord-watcher-context.service"
    };
    let rendered = fs::read_to_string(dir.join(unit)).unwrap();
    assert!(!rendered.contains("@ORCH_"));
    assert!(rendered.contains(".orch/state/watchers"));
    assert!(!mac || rendered.contains(".orch/logs/watchers/producer.stderr"));
    assert!(rendered.contains(if mac { "/a&amp;b" } else { "/a&b" }));
    assert!(dir.join(".registered-revision").is_file());
}

#[cfg(target_os = "macos")]
#[test]
fn failed_start_unloads_and_continues_without_revision() {
    let temp = home();
    let root = temp.path();
    let stub = MANAGER.replace("  print*", "  kickstart*context) exit 1;;\n  print*");
    fs::write(root.join("bin/launchctl"), stub).unwrap();
    fs::write(
        root.join(".claude/orchestration.toml"),
        "[watchers]\nservice=true\n[herdr]\nbin='/bin/herdr'\nsocket='/sock'\n[pr]\nauthor='me'\n",
    )
    .unwrap();
    let result = super::command(root, "none").output().unwrap();
    assert!(!result.status.success());
    let out = String::from_utf8_lossy(&result.stdout);
    assert!(
        out.contains("@step failed Set up background services"),
        "{out}"
    );
    assert!(out.contains("Failed:") && out.contains("@step done Update agent rules"));
    assert!(!out.contains("denies a forbidden command"));
    assert!(out.contains("not registered") && out.contains("context"));
    assert!(String::from_utf8_lossy(&result.stderr).contains("Run orch setup again"));
    let calls = fs::read_to_string(root.join("bin/services")).unwrap();
    assert!(
        calls
            .split_once("bootout ")
            .unwrap()
            .1
            .contains("bootstrap ")
    );
    assert!(
        !root
            .join(".claude/coordinator/watchers/.registered-revision")
            .exists()
    );
    assert!(root.join(".codex/AGENTS.md").is_file());
}

#[test]
fn live_install_names_owner_and_retry() {
    let tmp = home();
    let pid = std::process::id().to_string();
    std::os::unix::fs::symlink(&pid, tmp.path().join(".claude/.orch-install.lock")).unwrap();
    let output = super::command(tmp.path(), "none").output().unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains(&pid) && error.contains("when it ends"),
        "{error}"
    );
}

pub(super) fn assert_hints(output: &str, adapter: &str) {
    if adapter == "herdr" {
        return;
    }
    assert_eq!(output.matches("denies a forbidden command").count(), 2);
    for hint in [
        "claude auth login",
        "gh logged out",
        "gh auth login",
        "PATH setup",
        "fill in",
        "ORCH_PR_AUTHOR ORCH_CODEX_WORKER_MODEL",
        "repo settings",
        "Chrome PR tabs host",
    ] {
        assert!(output.contains(hint), "{hint}");
    }
}

#[test]
fn daily_map_template_runs_the_binary() {
    let temp = home();
    let root = temp.path();
    for manager in ["launchctl", "systemctl"] {
        fs::write(root.join("bin").join(manager), MANAGER).unwrap();
    }
    fs::write(
        root.join(".claude/orchestration.toml"),
        "[watchers]\nservice=true\n[herdr]\nbin='/bin/herdr'\nsocket='/sock'\n[legacy]\nmap_repo='/example/repo space'\n",
    )
    .unwrap();
    install_env(root, "none");
    let unit = if cfg!(target_os = "macos") {
        "macos/orch.coord-legacy-map.plist"
    } else {
        "linux/orch.coord-legacy-map.service"
    };
    let contents = fs::read_to_string(root.join(".claude/coordinator/service").join(unit)).unwrap();
    assert!(contents.contains(env!("CARGO_BIN_EXE_orch")));
    assert!(contents.contains("/example/repo space"));
    assert!(contents.contains("legacy") && contents.contains("map"));
    assert!(!contents.contains("@ORCH_"));
}
