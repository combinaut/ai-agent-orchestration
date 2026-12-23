use super::*;

pub(super) const CONFIG: &str = "watchers.service=true\nherdr.bin='/bin/herdr'\nherdr.socket='$HOME/socket&name'\npr.author='mine'\nstatusline.blocks=[]\n";

pub(super) fn managers(root: &Path) {
    for name in ["systemctl", "launchctl"] {
        fs::write(root.join("bin").join(name), integrations::MANAGER).unwrap();
    }
}

const MANAGER: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/bin/services"
state="$HOME/bin/${2##*/}"
case "$1" in
 print) test -f "$state";;
 bootout) test "${2##*/}" != "$STUCK" && rm -f "$state";;
 bootstrap)
   test -f "$3" && test -f "$HOME/.orch/state/watchers/host.json" || exit 1
   file=${3##*/}
   touch "$HOME/bin/${file%.plist}";;
 kickstart) exit 0;;
esac
"#;

#[test]
fn missing_herdr_skips_watcher_services() {
    let tmp = home();
    let root = tmp.path();
    fs::remove_file(root.join("bin/herdr")).unwrap();
    let out = command(root, "none")
        .env("PATH", format!("{}/bin:/usr/bin:/bin", root.display()))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains("Watcher services skipped because Herdr is unavailable.")
    );
    let calls = fs::read_to_string(root.join("bin/services")).unwrap_or_default();
    assert!(
        !calls.contains("bootstrap") && !calls.contains("enable"),
        "{calls}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn migrate_repair_and_disable() {
    let tmp = home();
    let root = tmp.path();
    let initial = command(root, "none")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .output()
        .unwrap();
    assert!(initial.status.success(), "{initial:?}");
    let dir = root.join("Library/LaunchAgents");
    let names = legacy_jobs(root, &dir);
    let mut cmd = command(root, "none");
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        fs::read_to_string(root.join(".orch/state/watchers/host.json")).unwrap(),
        "{\"legacy\":true}"
    );
    for name in names {
        let old = name.replacen("orch.", "com.combinaut.", 1);
        assert!(!dir.join(format!("{old}.plist")).exists());
        assert!(!root.join("bin").join(old).exists());
        assert!(root.join("bin").join(&name).exists(), "{name}");
        assert!(dir.join(format!("{name}.plist")).is_file());
    }
    repair(root, &dir, &mut cmd);
    disable(root, &dir, &mut cmd);
}

#[cfg(target_os = "macos")]
fn disable(root: &Path, dir: &Path, cmd: &mut Command) {
    let out = cmd
        .env_remove("STUCK")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    assert!(
        !root
            .join(".claude/coordinator/watchers/.registered-revision")
            .exists()
    );
}

#[cfg(target_os = "macos")]
fn repair(root: &Path, dir: &Path, cmd: &mut Command) {
    let log = root.join("bin/services");
    fs::write(&log, "").unwrap();
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let calls = fs::read_to_string(&log).unwrap();
    assert!(calls.lines().all(|s| s.starts_with("print ")), "{calls}");
    let hog = dir.join("orch.coord-watcher-hog.plist");
    fs::remove_file(&hog).unwrap();
    fs::remove_file(root.join("bin/orch.coord-watcher-host")).unwrap();
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let calls = fs::read_to_string(&log).unwrap();
    assert_eq!(calls.matches("bootstrap ").count(), 2, "{calls}");
    assert!(hog.is_file() && root.join("bin/orch.coord-watcher-host").exists());
    fs::write(&hog, "old copy").unwrap();
    let out = cmd.env("STUCK", "orch.coord-watcher-hog").output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("launchctl bootout"));
    assert_eq!(fs::read_to_string(hog).unwrap(), "old copy");
}

#[cfg(target_os = "macos")]
#[test]
fn read_only_folder_preserves_stale_job() {
    let tmp = home();
    let root = tmp.path();
    managers(root);
    let dir = root.join("Library/LaunchAgents");
    fs::create_dir_all(&dir).unwrap();
    let stale = dir.join("orch.coord-watcher-gone.plist");
    fs::write(&stale, "old").unwrap();
    fs::write(root.join(".claude/orchestration.toml"), CONFIG).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    let out = command(root, "none").output().unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!out.status.success() && stale.exists());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("not removed"),
        "{out:?}"
    );
    assert!(
        !fs::read_to_string(root.join("bin/services"))
            .unwrap()
            .contains("bootstrap")
    );
    assert!(
        !root
            .join(".claude/coordinator/watchers/.registered-revision")
            .exists()
    );
}

#[path = "services/migration.rs"]
mod migration;

#[cfg(target_os = "macos")]
fn legacy_jobs(root: &Path, dir: &Path) -> Vec<String> {
    fs::create_dir_all(dir).unwrap();
    fs::write(root.join("bin/launchctl"), MANAGER).unwrap();
    let old = root.join(".claude/coordinator/v2/prod-context");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("host.json"), "{\"legacy\":true}").unwrap();
    let config = root.join(".orch/settings.toml");
    fs::write(
        &config,
        format!("{CONFIG}legacy.map_repo='/example/repo'\n"),
    )
    .unwrap();
    let mut names = vec!["orch.coord-legacy-map".to_owned()];
    for entry in fs::read_dir("coordinator/watchers/service/macos").unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        names.push(name.strip_suffix(".plist.template").unwrap().into());
    }
    for name in &names {
        let old = name.replacen("orch.", "com.combinaut.", 1);
        fs::write(dir.join(format!("{old}.plist")), "old").unwrap();
        fs::write(root.join("bin").join(old), "").unwrap();
    }
    names
}

#[path = "services/stuck.rs"]
mod stuck;
