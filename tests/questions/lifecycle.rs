use super::{OPEN, command, fixture, fs, read};
use std::env;

#[path = "anchors.rs"]
mod anchors;

#[test]
fn probe() {
    if env::var_os("ORCH_TEST_QUESTION_PROBE").is_some() {
        let lock = fs::File::open(".answers.lock").unwrap();
        assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
        fs::write("checked", "ok").unwrap();
    }
}
#[test]
fn serialized_lookup() {
    for args in [["why", "why.md"], ["hide", "why"], ["close", "why"]] {
        let root = fixture();
        let d = root.path();
        let mut cmd = command(d, true);
        if args[0] != "why" {
            cmd.env("ROWS", OPEN);
        }
        assert!(
            cmd.env("ORCH_TEST_QUESTION_PROBE", env::current_exe().unwrap())
                .args(args)
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(read(d, "checked"), "ok");
    }
}
#[test]
fn fallback_and_caller() {
    let root = fixture();
    let d = root.path();
    for (rows, anchor) in [
        (r#"[{"pane_id":"todo","label":"To-do"}]"#, "todo"),
        (
            r#"[{"pane_id":"a","label":"Q: one"},{"pane_id":"b","label":"Q: two"}]"#,
            "b",
        ),
    ] {
        assert!(
            command(d, true)
                .env("ROWS", rows)
                .args(["why", "why.md"])
                .status()
                .unwrap()
                .success()
        );
        assert!(
            read(d, "calls").contains(&format!("pane split {anchor} --direction down --no-focus"))
        );
    }
    fs::write(d.join("why.asker-pane"), "todo").unwrap();
    assert!(
        command(d, true)
            .args(["why", "why.md"])
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(read(d, "why.asker-pane"), "caller\n");
    assert!(!read(d, "calls").contains("pane focus"));
}
#[test]
fn exact_close() {
    let root = fixture();
    let d = root.path();
    let rows = r#"[{"pane_id":"q","label":"Q: why","title":"old"},{"pane_id":"other","label":"Q: why-more","terminal_title_stripped":"Q: why"}]"#;
    let files = ["why.answer.seen", "why.asker-pane"];
    for file in files {
        fs::write(d.join(file), "yes").unwrap();
    }
    assert!(
        command(d, true)
            .env("ORCH_CLOSED_DIR", d.join("closed"))
            .env("ROWS", rows)
            .args(["close", "why"])
            .status()
            .unwrap()
            .success()
    );
    assert!(d.join("closed/q").exists());
    assert!(read(d, "calls").contains("pane close q"));
    assert!(!read(d, "calls").contains("pane close other"));
    assert!(!d.join("why.md").exists());
    for file in files {
        assert!(!d.join(file).exists());
    }
}
#[test]
fn invalid_forms() {
    let root = fixture();
    let d = root.path();
    for (args, status) in [
        (&["why", "missing.md"][..], 66),
        (&["gone", "gone.md"], 66),
        (&["../why", "why.md"], 64),
        (&["hide", "../why"], 64),
        (&["why", "why.md", "extra"], 64),
        (&["close", "why", "extra"], 64),
    ] {
        assert_eq!(
            command(d, true).args(args).output().unwrap().status.code(),
            Some(status)
        );
    }
    assert!(!d.join("calls").exists());
    let path = d.join("hide.md");
    fs::write(&path, "hide?").unwrap();
    for file in ["hide.md", path.to_str().unwrap()] {
        assert!(
            command(d, true)
                .args(["hide", file])
                .status()
                .unwrap()
                .success()
        );
    }
    assert_eq!(read(d, "calls").matches("pane rename q Q: hide").count(), 2);
}
#[test]
fn failed_launch() {
    for step in ["run", "rename", "split"] {
        let root = fixture();
        let d = root.path();
        let mut cmd = command(d, true);
        cmd.env("ORCH_CLOSED_DIR", d.join("closed"))
            .args(["why", "why.md"]);
        assert!(!cmd.env("FAIL", step).output().unwrap().status.success());
        assert_eq!(d.join("closed/q").exists(), step != "split");
        assert!(!d.join("why.opening").exists());
        if step == "split" {
            assert!(cmd.env_remove("FAIL").status().unwrap().success());
            assert!(!read(d, "calls").contains("pane close"));
        }
    }
}
#[test]
fn interrupted_open() {
    for marker in [None, Some("gone"), Some("caller")] {
        let root = fixture();
        let d = root.path();
        if let Some(id) = marker {
            fs::write(d.join("why.opening"), id).unwrap();
        }
        assert!(
            command(d, true)
                .env("CHECK_MARKER", "1")
                .args(["why", "why.md"])
                .status()
                .unwrap()
                .success()
        );
        let log = read(d, "calls");
        assert_eq!(log.contains("pane close"), marker == Some("caller"));
        assert_eq!(log.matches("pane split").count(), 1);
        assert!(!d.join("why.opening").exists());
    }
}

#[test]
fn pending_answers_block_close_and_reuse_after_hide() {
    for suffix in ["answer", "answer.processing", "claim.answer.processing"] {
        let root = fixture();
        let d = root.path();
        fs::write(d.join(format!("why.{suffix}")), "yes").unwrap();
        assert!(
            command(d, false)
                .env("ROWS", OPEN)
                .args(["ask", "hide", "why"])
                .status()
                .unwrap()
                .success()
        );
        let refused = |args: [&str; 2]| {
            let out = command(d, false).arg("ask").args(args).output().unwrap();
            assert!(!out.status.success(), "{args:?}");
            assert!(String::from_utf8_lossy(&out.stderr).contains("unread answer"));
        };
        refused(["close", "why"]);
        refused(["why", "why.md"]);
        assert!(
            command(d, false)
                .args(["watch", "answers", "--once", "--state-dir", "state"])
                .status()
                .unwrap()
                .success()
        );
        assert!(read(d, "state/answers.alerts").contains("ANSWER why: yes"));
    }
}
