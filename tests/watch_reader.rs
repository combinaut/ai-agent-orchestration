//! Monitor cursors and watcher startup.
use std::{fs, path::Path, process::Command};

fn orch(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .env("HOME", dir)
        .env("PATH", "/usr/bin:/bin");
    cmd
}

fn reader(dir: &Path) -> Command {
    let mut cmd = orch(dir);
    cmd.args(["read-alerts", "--once", "--state-dir"])
        .arg(dir)
        .arg("--cursor")
        .arg(dir.join("mine.json"))
        .args(["--modes", "host"]);
    cmd
}

#[test]
fn reader_preserves_terminal_events_and_resets() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let state = d.join("host.json");
    let mut data = serde_json::json!({"events":[{"seq":4,"line":r#"{"mode":"host","events":["MERGED x","OPEN y"]}"#}]});
    fs::write(&state, data.to_string()).unwrap();
    let out = reader(d).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("gap") && text.contains("MERGED") && !text.contains("OPEN"));
    assert_eq!(reader(d).output().unwrap().stdout, b"");
    data["reset"] = 1.into();
    data["events"][0]["seq"] = 1.into();
    fs::write(state, data.to_string()).unwrap();
    assert!(
        String::from_utf8(reader(d).output().unwrap().stdout)
            .unwrap()
            .contains("OPEN")
    );
}

#[test]
fn locked_or_oversized_inputs_leave_the_cursor_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let lock = fs::File::create(d.join("mine.lock")).unwrap();
    lock.lock().unwrap();
    assert!(!reader(d).output().unwrap().status.success());
    drop(lock);
    fs::File::create(d.join("host.json"))
        .unwrap()
        .set_len(16 * 1024 * 1024)
        .unwrap();
    assert!(!reader(d).output().unwrap().status.success());
    assert!(!d.join("mine.json").exists());
    fs::write(d.join("host.json"), r#"{"events":[]}"#).unwrap();
    assert!(reader(d).output().unwrap().status.success());
}

#[test]
fn watcher_caps_its_own_stderr_only() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let state = d.join(".orch/logs/watchers");
    fs::create_dir_all(&state).unwrap();
    for name in ["other.stderr", "answers.stderr"] {
        let file = state.join(name);
        fs::write(&file, "test").unwrap();
        let handle = fs::OpenOptions::new().append(true).open(&file).unwrap();
        let out = orch(d)
            .env("WATCHER_STDERR_MAX_BYTES", "4")
            .args(["watch", "answers", "--once"])
            .stderr(handle)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(fs::read(file).unwrap().is_empty(), name == "answers.stderr");
    }
}

#[test]
fn setup_blocks_writers_until_complete() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let journal = d.join(".orch/setup/journal");
    fs::create_dir_all(&journal).unwrap();
    fs::write(journal.join("services"), "[]").unwrap();
    let mut cmd = orch(d);
    cmd.args(["signal", "heartbeat"]);
    assert_eq!(cmd.output().unwrap().status.code(), Some(73));
    fs::write(journal.join("complete"), "1").unwrap();
    assert_ne!(cmd.output().unwrap().status.code(), Some(73));
}

#[test]
fn missing_state_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let out = orch(tmp.path())
        .args([
            "read-alerts",
            "--once",
            "--state-dir",
            "absent",
            "--cursor",
            "mine.json",
        ])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8(out.stderr).unwrap().contains("absent"));
}
