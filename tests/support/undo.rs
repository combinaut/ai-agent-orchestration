use super::{Path, command, fs, home, install};
use std::{
    os::unix::fs::{MetadataExt, symlink},
    process::Command,
    time::Duration,
};

fn undo(root: &Path) {
    let result = command(root, false, "none").arg("undo").output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!root.join(".orch/setup/journal").exists());
    assert!(!root.join(".orch/setup/undo-restart").exists());
}

#[test]
fn no_journal_has_no_side_effects() {
    let tmp = home();
    undo(tmp.path());
    assert!(!tmp.path().join(".orch").exists());
}

#[test]
fn current_data_and_original_commands_survive_a_round_trip() {
    let tmp = home();
    let root = tmp.path();
    let old = root.join(".claude");
    let command = root.join(".local/bin/orch-signal");
    fs::create_dir_all(command.parent().unwrap()).unwrap();
    symlink("/bin/echo", &command).unwrap();
    fs::create_dir_all(old.join("coordinator")).unwrap();
    fs::write(old.join("coordinator/notes.md"), "before").unwrap();
    install(root, false);
    let notes = root.join(".orch/notes/notes.md");
    fs::write(root.join("replacement"), "current").unwrap();
    fs::rename(root.join("replacement"), &notes).unwrap();
    let inode = notes.metadata().unwrap().ino();
    fs::write(root.join(".orch/state/context-usage/pane"), "usage").unwrap();
    undo(root);
    undo(root);
    restored(&old, &command, inode);

    install(root, false);
    assert_eq!(fs::read_to_string(notes).unwrap(), "current");
    assert_eq!(
        fs::read_to_string(old.join("context-usage/pane")).unwrap(),
        "usage"
    );
}

fn restored(old: &Path, command: &Path, inode: u64) {
    assert_eq!(fs::read_link(command).unwrap(), Path::new("/bin/echo"));
    assert_eq!(
        fs::read_to_string(old.join("settings.json")).unwrap(),
        r#"{"extra":1}"#
    );
    assert_eq!(
        fs::read_to_string(old.join("statusline-command.sh")).unwrap(),
        "original"
    );
    assert_eq!(
        old.join("coordinator/notes.md").metadata().unwrap().ino(),
        inode
    );
    assert!(!old.join("coordinator/notes.lock").is_symlink());
    assert!(!old.join("context-usage").is_symlink());
}
#[test]
fn live_monitor_keeps_its_channel_and_position() {
    let tmp = home();
    let root = tmp.path();
    let state = root.join(".claude/coordinator/watchers/prod-context");
    let beat = state.join("coordinator-feed.monitor");
    let mut monitor = Command::new(env!("CARGO_BIN_EXE_orch"))
        .args(["watch", "feed", "--interval", "1"])
        .env_clear()
        .env("HOME", root)
        .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
        .stdout(fs::File::create(root.join("received")).unwrap())
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(|| {
        wait_for(&beat, " ");
        let initial = fs::read_to_string(&beat).unwrap();
        install(root, false);
        assert_eq!(
            fs::read_to_string(&beat).unwrap().split_whitespace().last(),
            initial.split_whitespace().last()
        );
        undo(root);
        fs::write(
            state.join("coordinator-feed.log"),
            "now context: RECYCLE test (start)\n",
        )
        .unwrap();
        wait_for(&root.join("received"), "RECYCLE");
    });
    let pid = rustix::process::Pid::from_raw(i32::try_from(monitor.id()).unwrap()).unwrap();
    let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
    monitor.wait().unwrap();
    result.unwrap();
}

fn wait_for(file: &Path, needle: &str) {
    for _ in 0..100 {
        if fs::read_to_string(file).is_ok_and(|text| text.contains(needle)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("{} lacks {needle}", file.display());
}

#[cfg(target_os = "macos")]
#[test]
fn live_notifier_is_stopped_under_the_fence_and_restarted_after_activation() {
    let tmp = home();
    let root = tmp.path();
    notifier(root);
    install(root, false);
    undo(root);
    assert_eq!(
        fs::read_to_string(root.join("events")).unwrap(),
        "stop\nstart\nstop\nstart\n"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn failed_start_keeps_the_move_and_retries_on_rerun() {
    let tmp = home();
    let root = tmp.path();
    notifier(root);
    let output = command(root, false, "none")
        .env("FAIL_START", "1")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("orch.coord-notify.plist"));
    assert!(root.join(".orch/setup/journal/complete").is_file());
    install(root, false);
    assert!(root.join("running").is_file());
}

#[cfg(target_os = "macos")]
fn notifier(root: &Path) {
    let units = root.join("Library/LaunchAgents");
    fs::create_dir_all(&units).unwrap();
    fs::write(units.join("orch.coord-notify.plist"), "notify").unwrap();
    fs::write(root.join("running"), "").unwrap();
    fs::write(
        root.join("bin/launchctl"),
        r#"#!/bin/sh
journal="$HOME/.orch/setup/journal"
case "$1" in
 print) case "$2" in */orch.coord-notify) test -f "$HOME/running";; *) exit 1;; esac;;
 bootout) test -f "$journal/services" && test ! -f "$journal/complete" || exit 1
 echo stop >> "$HOME/events"
 mv "$HOME/running" "$HOME/stopped";;
 bootstrap) test -z "$FAIL_START" || exit 1
 test ! -d "$journal" || test -f "$journal/complete" || exit 1
 echo start >> "$HOME/events"
 mv "$HOME/stopped" "$HOME/running";;
 kickstart) test -f "$HOME/running";;
esac
"#,
    )
    .unwrap();
}

#[test]
fn upgrade_restores_executable_and_hooks() {
    let tmp = home();
    let root = tmp.path();
    fs::create_dir_all(root.join(".local/bin")).unwrap();
    symlink("/bin/echo", root.join(".local/bin/orch-signal")).unwrap();
    let signal = root.join(".local/bin/orch-signal");
    let original = fs::read_link(&signal).unwrap();
    let hooks = root.join(".claude/settings.json");
    let contents = fs::read(&hooks).unwrap();
    install(root, false);
    undo(root);
    assert_eq!(fs::read_link(&signal).unwrap(), original);
    assert_eq!(fs::read(hooks).unwrap(), contents);
    assert!(
        Command::new(signal)
            .arg("ready")
            .output()
            .unwrap()
            .status
            .success()
    );
}
