use super::*;
use crate::domain::remote::todo::{StuckReason, TodoKind, TodoStatus};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt};

fn collect(
    paths: &Paths,
    values: &Values,
    format: &NameFormat,
    agents: Option<&[Value]>,
    now: u64,
) -> TodoSnapshot {
    let live = agents.map(|a| Live::read(paths, &mut a.to_vec()).unwrap());
    Readings::default().collect(paths, Some((values, format.clone())), live, now)
}

fn write_todo_files(todo_dir: &Path, queue_dir: &Path) {
    fs::create_dir_all(todo_dir).unwrap();
    fs::create_dir_all(queue_dir).unwrap();
    fs::write(
        todo_dir.join("user-todo.md"),
        "## Harbor\n- [10m] Merge PR 12 -> https://github.com/example/shop/pull/12\n- [5m] Choose color [1: Blue] [2: Green]\n",
    )
    .unwrap();
    fs::write(todo_dir.join("user-todo.state.json"), "{}").unwrap();
    fs::write(
        todo_dir.join("user-todo-state.json"),
        r#"{"later":{"Harbor\u0000Choose color [1: Blue] [2: Green]":100.0}}"#,
    )
    .unwrap();
    fs::write(
        queue_dir.join("q1.json"),
        r#"{"item_id":"Harbor\u0000Choose color [1: Blue] [2: Green]","at":10.0}"#,
    )
    .unwrap();
}

fn write_workers_file(watch_dir: &Path) {
    fs::create_dir_all(watch_dir).unwrap();
    let payload = json!({
        "before": {
            "waiting": {
                "s1": { "row": {"pane_id": "p1", "name": "dock-tests"}, "since": 1000, "stage": 1, "owner": "Lantern" },
                "s2": { "row": {"pane_id": "p2", "name": "recovered"}, "since": 1000, "stage": 1, "owner": "Lantern" },
                "s3": { "row": {"pane_id": "p4", "name": "closed-pane"}, "since": 1000, "stage": 1, "owner": "Lantern" }
            },
            "bad": {},
            "architect_idle": {}
        }
    });
    fs::write(watch_dir.join("workers.json"), payload.to_string()).unwrap();
}

fn assert_stuck(snap: &TodoSnapshot) {
    let kinds: Vec<_> = snap
        .stuck
        .iter()
        .map(|s| (s.title.as_str(), &s.kind))
        .collect();
    let expected = [
        (
            "dock-tests",
            TodoKind::Stuck {
                reason: StuckReason::Waiting,
                minutes: Some(20),
            },
        ),
        (
            "lint-runner",
            TodoKind::Stuck {
                reason: StuckReason::Error,
                minutes: None,
            },
        ),
    ];
    let refs: Vec<_> = expected.iter().map(|(n, k)| (*n, k)).collect();
    assert_eq!(kinds, refs);
}

fn live_fixture() -> [Value; 3] {
    [
        json!({"pane_id": "p1", "name": "dock-tests", "agent_status": "idle"}),
        json!({"pane_id": "p2", "name": "recovered", "agent_status": "working"}),
        json!({"pane_id": "p3", "name": "lint-runner", "agent_status": "error", "workspace_id": "w1"}),
    ]
}

#[test]
fn collects_waits_queued_and_stuck_strictly_read_only_without_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let todo_dir = paths.orch.state("todo");
    let queue_dir = queue_dir(&paths);
    write_todo_files(&todo_dir, &queue_dir);
    write_workers_file(&paths.orch.state("watchers"));
    fs::set_permissions(&todo_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let live = live_fixture();
    let snap = collect(
        &paths,
        &Values::default(),
        &NameFormat::default(),
        Some(&live),
        2200,
    );
    fs::set_permissions(&todo_dir, fs::Permissions::from_mode(0o700)).unwrap();

    assert_eq!(snap.status, TodoStatus::Live);
    assert_eq!(
        (snap.merges.len(), snap.questions.len(), snap.stuck.len()),
        (1, 1, 2)
    );
    assert!(snap.questions[0].reminder_due);
    assert!(matches!(
        snap.questions[0].kind,
        TodoKind::Question { queued: true, .. }
    ));
    assert_stuck(&snap);
    assert!(!todo_dir.join("user-todo-state.lock").exists());
}

#[test]
fn unreadable_todo_file_reports_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let todo_dir = paths.orch.state("todo");
    fs::create_dir_all(&todo_dir).unwrap();
    fs::write(todo_dir.join("user-todo.md"), [0xff, 0xfe]).unwrap();
    assert!(
        collect(
            &paths,
            &Values::default(),
            &NameFormat::default(),
            None,
            2000
        )
        .failures
        .contains(&("To-do files", 2000))
    );
}

#[test]
fn inactive_source_cannot_reappear_through_a_queued_answer() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("todo");
    let queue = queue_dir(&paths);
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(&queue).unwrap();
    fs::write(dir.join("user-todo.md"), "Nothing waits on you.\n").unwrap();
    fs::write(
        dir.join("user-todo.state.json"),
        r#"{"inactive_sources":["workspace-w1.md"]}"#,
    )
    .unwrap();
    fs::write(
        queue.join("q.json"),
        r#"{"item_id":"workspace-w1.md\u0000Ship?","at":1}"#,
    )
    .unwrap();
    let snap = collect(&paths, &Values::default(), &NameFormat::default(), None, 10);
    assert_eq!(snap.total_count(), 0);
    assert!(snap.questions.is_empty());
}

#[test]
fn pending_generations_survive_dismissal() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("todo");
    let queue = queue_dir(&paths);
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(&queue).unwrap();
    fs::write(
        queue.join("q1.json"),
        r#"{"item_id":"Harbor\u0000Pick day?","generation":1,"at":5}"#,
    )
    .unwrap();
    for (raw, count) in [
        ("Nothing waits on you.\n", 1),
        ("## Harbor\n- Pick day?\n", 2),
    ] {
        fs::write(dir.join("user-todo.md"), raw).unwrap();
        let snap = collect(
            &paths,
            &Values::default(),
            &NameFormat::default(),
            Some(&[]),
            10,
        );
        assert_eq!(snap.total_count(), count);
        assert!(snap.questions.iter().any(|q| matches!(
            q.kind,
            TodoKind::Question { queued: true, .. }
        ) && q.title == "Pick day?"));
    }
}
