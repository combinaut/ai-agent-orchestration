use super::*;
use std::os::unix::fs::PermissionsExt;

fn write_todo_fixture(dir: &Path) -> (ReadPaths, String) {
    let output = dir.join("user-todo.md");
    let state = dir.join("user-todo.state.json");
    let hidden = dir.join("user-todo-state.json");
    fs::write(
        &output,
        "## Harbor\n- [10m] Open item\n- [20m] Due item\n- [30m] Snoozed item\n- [40m] Dismissed item\n",
    )
    .unwrap();
    fs::write(&state, "{}").unwrap();
    let hidden_json = serde_json::json!({
        "dismissed": ["Harbor\0Dismissed item"],
        "later": { "Harbor\0Due item": 100.0, "Harbor\0Snoozed item": 500.0 }
    })
    .to_string();
    fs::write(&hidden, &hidden_json).unwrap();
    let paths = ReadPaths {
        output,
        state,
        hidden,
        queue: dir.join("queue"),
    };
    (paths, hidden_json)
}

#[test]
fn read_rows_is_strictly_read_only_even_with_due_reminders() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (paths, hidden_json) = write_todo_fixture(dir);
    fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
    let result = read_rows(&paths, 200.0);
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();

    let rows = result.unwrap();
    assert_eq!(rows.open.len(), 2);
    assert_eq!(rows.snoozed, 1);
    assert!(rows.due.contains("Harbor\0Due item"));
    assert!(!dir.join("user-todo-state.lock").exists());
    assert_eq!(fs::read_to_string(&paths.hidden).unwrap(), hidden_json);
}

#[test]
fn read_queued_filters_delivered_discarded_and_oversized() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(
        dir.join("a.json"),
        r#"{"id":"1","at":20.0,"text":"Q1","answer":"A1"}"#,
    )
    .unwrap();
    fs::write(
        dir.join("b.json"),
        r#"{"id":"2","at":10.0,"text":"Q2","answer":"A2","delivered_at":15.0}"#,
    )
    .unwrap();
    fs::write(
        dir.join("c.json"),
        r#"{"id":"3","at":5.0,"text":"Q3","answer":"A3","discarded":true}"#,
    )
    .unwrap();
    let huge = format!(r#"{{"id":"4","at":1.0,"pad":"{}"}}"#, "x".repeat(70_000));
    fs::write(dir.join("d.json"), huge).unwrap();

    let rows = read_queued(dir).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], "1");
}

#[test]
fn paths_resolves_runtime_files_in_temp_home() {
    let tmp = tempfile::tempdir().unwrap();
    let resolved = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let p = paths(&resolved, &Values::default());
    assert!(p.output.ends_with("user-todo.md"));
    assert!(p.state.ends_with("user-todo.state.json"));
    assert!(p.hidden.ends_with("user-todo-state.json"));
    assert!(p.queue.ends_with("todo-answers"));
}
