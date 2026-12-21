use super::*;

const LABEL: &str = "orch.coord-watcher-gone";
const OLD: &str = "com.combinaut.coord-watcher-hog";
const MARKER: &str = ".claude/coordinator/watchers/.registered-revision";

#[cfg(target_os = "macos")]
fn unit(root: &Path, label: &str) -> std::path::PathBuf {
    root.join("Library/LaunchAgents")
        .join(format!("{label}.plist"))
}

#[cfg(target_os = "linux")]
fn unit(root: &Path, label: &str) -> std::path::PathBuf {
    root.join(".config/systemd/user")
        .join(format!("{label}.service"))
}

fn stuck(label: &str, enabled: bool, register: bool) {
    let temp = home();
    let root = temp.path();
    managers(root);
    fs::write(root.join(".claude/orchestration.toml"), CONFIG).unwrap();
    let mut cmd = command(root, false, "none");
    let first = cmd
        .env("ORCH_WATCHERS_SERVICE", if register { "1" } else { "0" })
        .output()
        .unwrap();
    assert!(first.status.success(), "{first:?}");
    let marker = root.join(MARKER);
    assert_eq!(marker.exists(), register);
    if !register && !enabled {
        fs::write(&marker, "old revision").unwrap();
    }
    let path = unit(root, label);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "stale").unwrap();
    fs::write(root.join("bin").join(label), "").unwrap();
    stuck_managers(root);
    let log = root.join("bin/services");
    fs::write(log, "").unwrap();
    let out = cmd
        .env("STUCK", label)
        .env("ORCH_WATCHERS_SERVICE", if enabled { "1" } else { "0" })
        .output()
        .unwrap();
    check_refusal(root, label, &out);
}

fn check_refusal(root: &Path, label: &str, out: &std::process::Output) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("not removed"),
        "{out:?}"
    );
    assert!(!String::from_utf8_lossy(&out.stdout).contains("Done:"));
    assert_eq!(fs::read_to_string(unit(root, label)).unwrap(), "stale");
    assert!(!root.join(MARKER).exists());
    let calls = fs::read_to_string(root.join("bin/services")).unwrap();
    assert!(calls.contains(label), "{calls}");
    assert!(
        !calls.contains("bootstrap") && !calls.contains("enable --now"),
        "{calls}"
    );
    if label == OLD {
        assert!(!root.join("bin/orch.coord-watcher-hog").exists());
    }
}

#[test]
fn stale_job_blocks_registration() {
    stuck(LABEL, true, false);
}
#[test]
fn disabled_services_drop_revision() {
    stuck(LABEL, false, true);
}
#[test]
fn stale_only_failure_drops_revision() {
    stuck(LABEL, false, false);
}
#[test]
fn upgrade_waits_for_old_job() {
    stuck(OLD, true, false);
}

fn stuck_managers(root: &Path) {
    fs::write(root.join("bin/launchctl"), MANAGER).unwrap();
    fs::write(
        root.join("bin/systemctl"),
        r#"#!/bin/sh
echo "$*" >> "$HOME/bin/services"
case "$*" in
  *is-active*) test "$4" = "$STUCK.service";;
  *disable*) test "$4" != "$STUCK.service";;
esac
"#,
    )
    .unwrap();
}
