//! Isolated question lifecycle.
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::Command,
};
const ORCH: &str = env!("CARGO_BIN_EXE_orch");
const ROWS: &str = r#"[{"pane_id":"caller"},{"pane_id":"todo","label":"To-do"}]"#;
const OPEN: &str = r#"[{"pane_id":"q","label":"Q: why"}]"#;
fn fixture() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("herdr");
    fs::write(
        &bin,
        r#"#!/bin/sh
echo "$*" >> "$HOME/calls"
[ "$2" != close ] || [ -f "$HOME/why.md" ] || exit 1
[ "$2" != list ] || [ -z "$ORCH_TEST_QUESTION_PROBE" ] || "$ORCH_TEST_QUESTION_PROBE" --exact lifecycle::probe >/dev/null || exit 1
[ "$2" != "$FAIL" ] || exit 1
if [ -n "$CHECK_MARKER" ]; then
case "$2" in split) [ ! -e "$HOME/why.opening" ] || exit 1;; rename) read -r id < "$HOME/why.opening"; [ "$id" = q ] || exit 1;; esac
fi
case "$2" in
list) echo "{\"result\":{\"panes\":$ROWS}}";;
split) echo '{"result":{"pane":{"pane_id":"q"}}}';;
get) echo '{"result":{}}';;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(bin, fs::Permissions::from_mode(0o700)).unwrap();
    symlink(ORCH, root.path().join("ask-user-question")).unwrap();
    fs::write(root.path().join("why.md"), "why").unwrap();
    root
}
fn command(dir: &Path, alias: bool) -> Command {
    let mut cmd = if alias {
        Command::new(dir.join("ask-user-question"))
    } else {
        Command::new(ORCH)
    };
    cmd.current_dir(dir)
        .env_clear()
        .env("HOME", dir)
        .env("PATH", dir)
        .env("ORCH_USER_QUESTIONS_DIR", dir)
        .env("HERDR_PANE_ID", "caller")
        .env("ROWS", ROWS);
    cmd
}
fn read(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap()
}
#[test]
fn hide_and_close() {
    let root = fixture();
    let d = root.path();
    fs::write(d.join("why.asker-pane"), "caller").unwrap();
    let run = |verb: &str| {
        command(d, false)
            .env("ROWS", OPEN)
            .env("FAIL", "get")
            .args(["ask", verb, "why"])
            .output()
            .map(|out| {
                if out.status.success() {
                    assert!(out.stderr.is_empty(), "{out:?}");
                }
                out.status
            })
            .unwrap()
    };
    assert_eq!(run("why").code(), Some(66));
    fs::write(d.join("why.12.answer.seen"), "yes").unwrap();
    assert!(run("hide").success());
    assert!(d.join("why.md").exists());
    assert!(run("close").success());
    assert!(!d.join("why.md").exists());
    assert!(!d.join("why.12.answer.seen").exists());
    assert!(!d.join("why.asker-pane").exists());
}
#[test]
fn missing_and_empty_questions() {
    let root = fixture();
    let dir = root.path();
    fs::write(dir.join("why.md"), "  \n").unwrap();
    for (file, problem) in [("missing.md", "does not exist"), ("why.md", "empty")] {
        let out = command(dir, false)
            .args(["ask", "why", file])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(66), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(problem),
            "{out:?}"
        );
    }
    assert!(!dir.join("calls").exists());
}

#[test]
fn invalid_and_failed() {
    let root = fixture();
    let d = root.path();
    let run = |args: &[&str], rows: &str, fail: &str| {
        command(d, false)
            .arg("ask")
            .args(args)
            .env("ROWS", rows)
            .env("FAIL", fail)
            .output()
            .unwrap()
            .status
            .code()
            .unwrap()
    };
    for args in [&["why"][..], &["close", "../why"]] {
        assert_eq!(run(args, ROWS, ""), 64);
    }

    assert_eq!(run(&["why", "why.md"], OPEN, ""), 73);
    assert_eq!(run(&["why", "why.md"], "[]", ""), 69);
    assert_eq!(run(&["why", "why.md"], ROWS, "rename"), 1);
    assert!(read(d, "calls").contains("pane close q"));
    assert!(!d.join("why.opening").exists());
    assert_eq!(run(&["close", "why"], OPEN, "close"), 1);
    check_failed_close(d);
}
fn check_failed_close(d: &Path) {
    assert!(d.join("why.md").exists());
    assert!(
        !d.join(".claude/coordinator/watchers/prod-context/closed/q")
            .exists()
    );
}
#[test]
fn reminders_use_saved_asker_and_retry() {
    let root = fixture();
    let d = root.path();
    let watch = |fail: &str| {
        command(d, false)
            .args(["watch", "answers", "--once", "--state-dir", "state"])
            .env("FAIL", fail)
            .status()
            .unwrap()
            .success()
    };
    fs::write(d.join("why.remind"), "1.0\n").unwrap();
    fs::write(d.join("why.asker-pane"), "todo\n").unwrap();
    fs::write(d.join("why.answer"), "legacy\n").unwrap();
    assert!(watch("split"));
    assert!(d.join("why.remind").exists());
    assert!(
        fs::read_dir(d).unwrap().any(|e| e
            .unwrap()
            .path()
            .extension()
            .is_some_and(|s| s == "seen"))
    );
    assert!(watch(""));
    assert!(!d.join("why.remind").exists());
    assert!(watch(""));
    assert_eq!(read(d, "calls").matches("pane split todo").count(), 2);
}
#[path = "questions/pty.rs"]
mod pty;
#[path = "support/terminal.rs"]
mod terminal;
#[test]
fn stale_open_and_inherited_lock() {
    let root = fixture();
    let d = root.path();
    fs::write(d.join("why.opening"), "caller\n").unwrap();
    let lock = fs::File::create(d.join(".answers.lock")).unwrap();
    lock.lock().unwrap();
    let child = command(d, true)
        .args(["why", "why.md"])
        .env("ORCH_ANSWERS_LOCK_HELD", "1")
        .status()
        .unwrap();
    assert!(child.success());
    let calls = read(d, "calls");
    assert!(calls.find("pane close caller").unwrap() < calls.find("pane split").unwrap());
    assert!(!d.join("why.opening").exists());
}
#[path = "questions/process.rs"]
mod process;

#[test]
fn question_subcommand_opens_pane() {
    let root = fixture();
    let dir = root.path();
    let result = command(dir, false)
        .args(["ask-user-question", "why", "why.md"])
        .output()
        .unwrap();
    assert!(result.status.success());
    assert_eq!(read(dir, "why.asker-pane"), "caller\n");
    assert!(read(dir, "calls").contains("pane run q exec "));
}
#[path = "questions/lifecycle.rs"]
mod lifecycle;
#[path = "questions/todo.rs"]
mod todo;
