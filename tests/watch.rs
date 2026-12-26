//! Isolated watcher restart and native delivery checks.
use rusqlite::Connection;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn watch(root: &Path, mode: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .args(["watch", mode, "--once", "--state-dir"])
        .arg(root);
    cmd
}
fn run(root: &Path, mode: &str) {
    let result = watch(root, mode).output().unwrap();
    assert!(
        result.status.success(),
        "{:?} {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
}
fn setup(root: &Path) {
    let questions = root.join(".claude/coordinator/questions");
    fs::create_dir_all(&questions).unwrap();
    fs::write(questions.join("test.md"), "Question").unwrap();
    fs::write(questions.join("test.answer"), "Yes\nplease").unwrap();
    run(root, "answers");
    run(root, "answers");
    run(root, "inbox");
    assert!(root.join("inbox.heartbeat").is_file());
    assert_eq!(
        fs::read_to_string(root.join("coordinator-feed.log"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    let binding = root.join(".claude/coordinator/watchers/bindings/coordinator.json");
    fs::create_dir_all(binding.parent().unwrap()).unwrap();
    fs::write(
        &binding,
        r#"{"runtime":"codex","session_id":"00000000-1111-2222-3333-444444444444"}"#,
    )
    .unwrap();
    fs::set_permissions(binding, fs::Permissions::from_mode(0o600)).unwrap();
}
fn sender(root: &Path, body: &str) {
    let path = root.join("codex");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}
fn due(root: &Path) {
    let db = Connection::open(root.join("state.db")).unwrap();
    assert_eq!(db.execute("UPDATE outbox SET due=0", []).unwrap(), 1);
}
#[test]
fn missing_coordinator_is_reported_once_per_outage() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    setup(root);
    let binding = root.join(".claude/coordinator/watchers/bindings/coordinator.json");
    let data = fs::read(&binding).unwrap();
    fs::remove_file(&binding).unwrap();
    for (bound, expected) in [(false, 1), (false, 0), (true, 0), (false, 1)] {
        if bound {
            fs::write(&binding, &data).unwrap();
            fs::set_permissions(&binding, fs::Permissions::from_mode(0o600)).unwrap();
        }
        due(root);
        let result = watch(root, "inbox").output().unwrap();
        assert!(result.status.success());
        let stderr = String::from_utf8(result.stderr).unwrap();
        assert_eq!(
            stderr.matches("No Coordinator is bound").count(),
            expected,
            "{stderr}"
        );
        if bound {
            fs::remove_file(&binding).unwrap();
        }
    }
}

#[test]
fn duplicate_watcher_names_the_running_job() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let lock = fs::File::create(root.join("feed.lock")).unwrap();
    lock.lock().unwrap();
    let result = watch(root, "feed").output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("a feed watcher is already running"));
}

#[test]
fn kill_before_delivery() {
    restart(false);
}
#[test]
fn kill_after_delivery() {
    restart(true);
}
fn restart(delivered: bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    setup(root);
    let send = r#"echo "$*" >> "$HOME/messages""#;
    let body = if delivered { send } else { "" };
    sender(root, &format!("{body}\nkill -TERM \"$PPID\""));
    due(root);
    assert!(!watch(root, "inbox").status().unwrap().success());
    due(root);
    sender(root, send);
    run(root, "inbox");
    run(root, "inbox");
    let text = fs::read_to_string(root.join("messages")).unwrap();
    assert!(text.contains("queue --thread"));
    assert!(text.contains("ANSWER test: Yes please (start)"));
    assert_eq!(text.lines().count(), 1 + usize::from(delivered));
    assert_eq!(text.lines().next(), text.lines().last());
}

#[path = "support/watch_deadline.rs"]
mod deadline;

#[test]
fn panel_and_usage_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let coord = root.join(".claude/coordinator");
    let status = coord.join("status");
    fs::create_dir_all(&status).unwrap();
    run(root, "todo");
    fs::write(
        status.join("Kit.md"),
        "## Waits on the user\n- Deploy? -> link\n",
    )
    .unwrap();
    run(root, "todo");
    let panel = fs::read_to_string(coord.join("user-todo.md")).unwrap();
    assert_eq!(panel, "\n## Kit.md\n- [now] Deploy? -> link\n");
    let alerts = fs::read_to_string(root.join("todo.alerts")).unwrap();
    assert!(alerts.contains("TODO 1 new: Kit.md: Deploy? -> link"));
    let usage = root.join(".claude/context-usage");
    fs::create_dir_all(&usage).unwrap();
    fs::write(usage.join("test.usage"), r#"{"seven_day_pct":42}"#).unwrap();
    run(root, "usage");
    let data = fs::read_to_string(coord.join("usage-cache.json")).unwrap();
    assert!(data.contains("\"used\":42"));
}

#[test]
fn preview_preserves_answers_and_slot_events() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let questions = root.join(".claude/coordinator/questions");
    let slots = root.join(".claude/heavy-slots");
    fs::create_dir_all(&questions).unwrap();
    fs::create_dir_all(&slots).unwrap();
    fs::write(slots.join(".events"), "unclaimed").unwrap();
    fs::write(questions.join("test.md"), "?").unwrap();
    fs::write(questions.join("test.answer"), "yes").unwrap();
    let output = watch(root, "cycle").output().unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("ANSWER test: yes"));
    assert!(questions.join("test.answer").exists());
    assert!(slots.join(".events").exists());
    assert!(!root.join("coordinator-feed.log").exists());
    assert!(!root.join("state.db").exists());
}

#[test]
fn wake_rechecks_live_codex_and_clears_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let signals = root.join(".claude/coordinator/worker-signals");
    fs::create_dir_all(&signals).unwrap();
    let id = "signal-0123456789abcdef0123456789abcdef";
    let record = serde_json::json!({"id":id,"kind":"question","owner":"w1","workspace":"w2","pane":"p1","deadline":4_000_000_000_i64,"cleanup":true,"resume_answer":"go"});
    let file = signals.join(format!("{id}.json"));
    fs::write(&file, record.to_string()).unwrap();
    sender(
        root,
        r#"case "$1" in
 agent) echo '{"result":{"agents":[{"agent":"codex","pane_id":"p1","workspace_id":"w2","agent_status":"idle","agent_session":{"value":"00000000-1111-2222-3333-444444444444"}}]}}' ;;
 workspace) echo '{"result":{"workspaces":[{"workspace_id":"w2","tokens":{"owner":"w1"}}]}}' ;;
 esac"#,
    );
    fs::rename(root.join("codex"), root.join("herdr")).unwrap();
    sender(root, r#"echo "$*" >> "$HOME/messages""#);
    run(root, "workers");
    run(root, "inbox");
    assert!(!file.exists());
    let text = fs::read_to_string(root.join("messages")).unwrap();
    assert!(text.contains("Recovery answer: go"));
    assert!(!root.join("coordinator-feed.log").exists());
}
#[test]
fn malformed_claim_does_not_block_another_question() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let q = root.join(".claude/coordinator/questions");
    fs::create_dir_all(&q).unwrap();
    for slug in ["one", "two"] {
        fs::write(q.join(format!("{slug}.md")), "question").unwrap();
        fs::write(q.join(format!("{slug}.answer")), "yes").unwrap();
    }
    fs::write(q.join("one.first.answer.processing"), [255]).unwrap();
    run(root, "answers");
    assert!(q.join("one.answer").exists());
    let events = fs::read_to_string(root.join("answers.alerts")).unwrap();
    assert!(events.contains("ANSWER two: yes"));
    assert!(events.contains("ANSWERS READFAIL"));
}

#[path = "support/watch_first_run.rs"]
mod first_run;

#[path = "support/watch_services.rs"]
mod services;

#[path = "support/watch_quota.rs"]
mod quota;
