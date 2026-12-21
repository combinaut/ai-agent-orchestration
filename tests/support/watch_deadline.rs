use super::{fs, sender};
use rustix::time::{ClockId, clock_gettime};
use std::{
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn github_deadline_ends_hanging_reader() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    sender(
        root,
        r#"/usr/bin/mkfifo "$HOME/block"
echo $$ > "$HOME/gh.pid"
exec /bin/cat "$HOME/block""#,
    );
    fs::rename(root.join("codex"), root.join("gh")).unwrap();
    let mono = Duration::try_from(clock_gettime(ClockId::Monotonic)).unwrap();
    let deadline = mono + Duration::from_secs(3);
    let start = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .env("ORCH_WATCHERS_PR_SCOPE", "repo:test/example")
        .env("ORCH_SCAN_END", deadline.as_secs_f64().to_string())
        .args(["watch", "prs", "--scan", "--state-dir"])
        .arg(root)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("deadline exceeded"), "{error}");
    assert!(start.elapsed().as_secs() < 40);
    let raw = fs::read_to_string(root.join("gh.pid")).unwrap();
    let pid = rustix::process::Pid::from_raw(raw.trim().parse().unwrap()).unwrap();
    assert_eq!(
        rustix::process::test_kill_process(pid),
        Err(rustix::io::Errno::SRCH)
    );
    assert!(!root.join("prs.json").exists());
}
