use super::{ExitCode, Value, env, fs, sandbox};
use serde_json::json;
use std::{io::Write, path::Path, process::Command};

pub(super) fn run() {
    permission_denial_is_terminal();
    cooldown_exceeding_timeout_fails_fast();
    write_waits_for_short_cooldown();
    short_timeout_blocks_write();
    backoff_settings_require_finite_nonnegative_values();
    failed_accounting_keeps_output();
    missing_holder_preserves_success();
}

pub(super) fn deny() -> ExitCode {
    eprintln!(
        "< HTTP/2 403\n< Content-Type: application/json\n\n{{\"message\":\"Resource not accessible by integration\"}}\n* Request took 1ms\ngh: Resource not accessible by integration (HTTP 403)"
    );
    ExitCode::FAILURE
}

pub(super) fn remove_holder() -> ExitCode {
    let dir = std::path::PathBuf::from(env::var_os("GITHUB_POLL_STATE_DIR").unwrap());
    fs::remove_file(dir.join("github-write-holder.json")).unwrap();
    println!("created");
    ExitCode::SUCCESS
}

pub(super) fn record_start() -> ExitCode {
    let path = env::var_os("FAKE_GH_STARTS").unwrap();
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(log, "{}", wall_seconds()).unwrap();
    ExitCode::SUCCESS
}

fn wall_seconds() -> f64 {
    jiff::Timestamp::now().as_duration().as_secs_f64()
}

fn recording_write(path: &Path, timeout: &str) -> Command {
    let mut cmd = sandbox(path);
    cmd.env("FAKE_GH", "record-start")
        .env("FAKE_GH_STARTS", path.join("gh-starts"))
        .args([
            "write",
            "--timeout",
            timeout,
            "api",
            "--method",
            "POST",
            "test",
        ]);
    cmd
}

fn permission_denial_is_terminal() {
    let root = tempfile::tempdir().unwrap();
    let result = sandbox(root.path())
        .env("FAKE_GH", "denied")
        .args(["write", "--timeout", "5", "api", "--method", "POST", "test"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    let data: Value =
        serde_json::from_slice(&fs::read(root.path().join("github.json")).unwrap()).unwrap();
    assert_eq!(data["callers"]["github_write.py"]["started"], 1);
    assert_eq!(data["callers"]["github_write.py"]["limited"], 0);
    assert_eq!(data["until"], 0);
    assert_eq!(
        result.stderr,
        b"gh: Resource not accessible by integration (HTTP 403)\n"
    );
}

fn cooldown_exceeding_timeout_fails_fast() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("github.json");
    let state = json!({"until": jiff::Timestamp::now().as_second() + 120}).to_string();
    fs::write(&path, &state).unwrap();
    assert_refused(
        &mut recording_write(root.path(), "2.5"),
        root.path(),
        "caller timeout would expire",
    );
    assert_eq!(fs::read_to_string(path).unwrap(), state);
    assert!(!root.path().join("github-write-holder.json").exists());
}

fn write_waits_for_short_cooldown() {
    let root = tempfile::tempdir().unwrap();
    let until = wall_seconds() + 2.;
    fs::write(
        root.path().join("github.json"),
        json!({"until": until}).to_string(),
    )
    .unwrap();
    let result = recording_write(root.path(), "10").output().unwrap();
    assert!(result.status.success(), "{result:?}");
    let starts = fs::read_to_string(root.path().join("gh-starts")).unwrap();
    assert_eq!(starts.lines().count(), 1, "{starts:?}");
    let started = starts.trim().parse::<f64>().unwrap();
    assert!(
        started >= until,
        "started at {started} before cooldown ended at {until}"
    );
}

fn short_timeout_blocks_write() {
    let root = tempfile::tempdir().unwrap();
    assert_refused(
        &mut recording_write(root.path(), "1.5"),
        root.path(),
        "timeout exhausted before an attempt",
    );
    assert!(!root.path().join("github.json").exists());
}

fn backoff_settings_require_finite_nonnegative_values() {
    for value in ["-1", "nan", "inf"] {
        let root = tempfile::tempdir().unwrap();
        assert_refused(
            recording_write(root.path(), "10").env("GITHUB_WRITE_BACKOFF_BASE", value),
            root.path(),
            "backoff base must be non-negative",
        );
    }
    let root = tempfile::tempdir().unwrap();
    let result = recording_write(root.path(), "10")
        .env("GITHUB_WRITE_BACKOFF_BASE", "0")
        .env("GITHUB_WRITE_JITTER_MAX", "0")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let starts = fs::read_to_string(root.path().join("gh-starts")).unwrap();
    assert_eq!(starts.lines().count(), 1, "{starts:?}");
}

fn assert_refused(cmd: &mut Command, path: &Path, message: &str) {
    let result = cmd.output().unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert!(stderr.contains(message), "{stderr}");
    assert!(!path.join("gh-starts").exists());
}

fn missing_holder_preserves_success() {
    let root = tempfile::tempdir().unwrap();
    let result = sandbox(root.path())
        .env("FAKE_GH", "remove-holder")
        .args(["write", "--timeout", "5", "api", "--method", "POST", "test"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    assert_eq!(result.stdout, b"created\n");
}

pub(super) fn bad_holder() -> ExitCode {
    let dir = std::path::PathBuf::from(env::var_os("GITHUB_POLL_STATE_DIR").unwrap());
    let holder = dir.join("holder.json");
    let start = std::time::Instant::now();
    while !fs::read_to_string(&holder).unwrap().contains("gh_pid") {
        assert!(start.elapsed().as_secs() < 3);
        std::thread::yield_now();
    }
    fs::write(holder, "[").unwrap();
    println!("created");
    ExitCode::SUCCESS
}

fn failed_accounting_keeps_output() {
    let root = tempfile::tempdir().unwrap();
    let result = sandbox(root.path())
        .env("FAKE_GH", "bad-holder")
        .args(["write", "--timeout", "5", "api", "--method", "POST", "test"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    assert_eq!(result.stdout, b"created\n");
    assert!(String::from_utf8_lossy(&result.stderr).contains("EOF"));
}
