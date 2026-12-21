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

#[test]
fn watcher_removes_invalid_reminder_entries_once() {
    let root = fixture();
    let d = root.path();
    let large = d.join("why.remind");
    let linked = d.join("linked.remind");
    let directory = d.join("empty.remind");
    fs::write(&large, format!("1{}", " ".repeat(1024))).unwrap();
    std::os::unix::fs::symlink("why.md", &linked).unwrap();
    fs::create_dir(&directory).unwrap();
    let scan = || {
        let run = command(d, false)
            .args(["watch", "answers", "--scan", "--state-dir", "state"])
            .output()
            .unwrap();
        assert!(run.status.success(), "{run:?}");
        assert!(run.stderr.is_empty(), "{run:?}");
    };
    scan();
    for path in [&large, &linked, &directory] {
        assert!(
            matches!(path.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
        );
    }
    scan();
    assert_eq!(read(d, "why.md"), "why");
    assert!(!d.join("calls").exists());
}
#[test]
fn reminder_anchors() {
    for saved in [None, Some("gone"), Some("original")] {
        let root = fixture();
        let d = root.path();
        if let Some(id) = saved {
            fs::write(d.join("why.asker-pane"), id).unwrap();
        }
        fs::write(d.join("why.remind"), "1").unwrap();
        fs::write(d.join("why.answer"), "yes").unwrap();
        let mut watch = command(d, false);
        watch.args(["watch","answers","--scan","--state-dir","state"]).env("ROWS",r#"[{"pane_id":"caller"},{"pane_id":"original"},{"pane_id":"todo","label":"To-do"}]"#);
        assert!(
            watch
                .env("ORCH_WATCH_PREVIEW", "1")
                .output()
                .unwrap()
                .status
                .success()
        );
        assert_eq!(read(d, "why.answer"), "yes");
        assert!(
            watch
                .env_remove("ORCH_WATCH_PREVIEW")
                .output()
                .unwrap()
                .status
                .success()
        );
        let target = if saved == Some("original") {
            "original"
        } else {
            "todo"
        };
        assert!(read(d, "calls").contains(&format!("pane split {target} ")));
        assert_eq!(d.join("why.asker-pane").exists(), saved == Some("original"));
        assert!(!d.join("why.answer").exists());
    }
}
