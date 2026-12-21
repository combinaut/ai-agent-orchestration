use super::{command, fixture, fs, read};
use rustix::process::{Pid, test_kill_process};
#[test]
fn interruption_stops_the_group_before_unlock() {
    let root = fixture();
    let d = root.path();
    fs::write(
        d.join("herdr"),
        r#"#!/bin/sh
echo $$ > "$HOME/pid"
kill -TERM "$PPID"
exec /bin/sleep 30
"#,
    )
    .unwrap();
    let result = command(d, true).args(["why", "why.md"]).status().unwrap();
    assert_eq!(result.code(), Some(124));
    let pid = Pid::from_raw(read(d, "pid").trim().parse().unwrap()).unwrap();
    assert_eq!(test_kill_process(pid), Err(rustix::io::Errno::SRCH));
    fs::File::open(d.join(".answers.lock"))
        .unwrap()
        .try_lock()
        .unwrap();
}
#[test]
fn preview_retains_due_and_invalid_markers() {
    let root = fixture();
    let d = root.path();
    fs::write(d.join("why.remind"), "1.0").unwrap();
    fs::write(d.join("orphan.remind"), "bad").unwrap();
    let scan = || {
        let mut cmd = command(d, false);
        cmd.args(["watch", "answers", "--scan", "--state-dir", "state"]);
        cmd
    };
    assert!(
        scan()
            .env("ORCH_WATCH_PREVIEW", "1")
            .status()
            .unwrap()
            .success()
    );
    assert!(d.join("why.remind").exists() && d.join("orphan.remind").exists());
    assert!(!d.join("calls").exists());
    assert!(scan().status().unwrap().success());
    assert!(!d.join("why.remind").exists() && !d.join("orphan.remind").exists());
    assert!(read(d, "calls").contains("pane split todo "));
}
