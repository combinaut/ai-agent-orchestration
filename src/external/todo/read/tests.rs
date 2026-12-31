use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn fixture_paths(dir: &Path) -> ReadPaths {
    let output = dir.join("user-todo.md");
    let state = dir.join("user-todo.state.json");
    let hidden = dir.join("user-todo-state.json");
    ReadPaths {
        output,
        state,
        hidden,
    }
}

fn write_todo_fixture(dir: &Path) -> (ReadPaths, String) {
    let paths = fixture_paths(dir);
    fs::write(
        &paths.output,
        "## Harbor\n- [10m] Open item\n- [20m] Due item\n- [30m] Snoozed item\n- [40m] Dismissed item\n",
    )
    .unwrap();
    fs::write(&paths.state, "{}").unwrap();
    let hidden_json = serde_json::json!({
        "dismissed": ["Harbor\0Dismissed item"],
        "later": { "Harbor\0Due item": 100.0, "Harbor\0Snoozed item": 500.0 }
    })
    .to_string();
    fs::write(&paths.hidden, &hidden_json).unwrap();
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
fn reads_full_queue_and_reports_partial_reads() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for n in 0..200 {
        let record = serde_json::json!({"item_id":format!("A\0{n}"),"at":n,"discarded":n==0,"delivered_at":(1..199).contains(&n).then_some(10)});
        fs::write(dir.join(format!("{n}.json")), record.to_string()).unwrap();
    }
    let rows = read_queued(dir).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].text, "199");
    fs::write(dir.join("extra.json"), r#"{"item_id":"A\u0000B","at":5}"#).unwrap();
    assert!(read_queued(dir).is_err());
}

#[test]
fn damaged_queue_is_unavailable() {
    let tmp = tempfile::tempdir().unwrap();
    for raw in ["{".into(), " ".repeat(70_000)] {
        fs::write(tmp.path().join("bad.json"), raw).unwrap();
        assert!(read_queued(tmp.path()).is_err());
    }
}

#[test]
fn paths_resolves_runtime_files_in_temp_home() {
    let tmp = tempfile::tempdir().unwrap();
    let resolved = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let p = paths(&resolved, &Values::default());
    assert!(p.output.ends_with("user-todo.md"));
    assert!(p.state.ends_with("user-todo.state.json"));
    assert!(p.hidden.ends_with("user-todo-state.json"));
    assert!(queue(&resolved).ends_with("todo-answers"));
}

#[test]
fn damaged_files_fail_and_duplicates_count_once() {
    let tmp = tempfile::tempdir().unwrap();
    let p = fixture_paths(tmp.path());
    fs::write(&p.output, "## Harbor\n- One\n- One\n").unwrap();
    assert_eq!(read_rows(&p, 0.).unwrap().open.len(), 1);
    fs::write(&p.state, "{").unwrap();
    assert!(read_rows(&p, 0.).is_err());
    fs::write(&p.state, "{}").unwrap();
    for raw in [
        "## Harbor.md\ntruncated",
        "## Harbor\n- One\n- cut",
        "## Harbor\n",
    ] {
        fs::write(&p.output, raw).unwrap();
        assert!(read_rows(&p, 0.).is_err());
    }
}

#[test]
fn missing_markdown_keeps_inactive_sources() {
    let dir = tempfile::tempdir().unwrap();
    let paths = fixture_paths(dir.path());
    fs::write(&paths.state, r#"{"inactive_sources":["workspace-w1.md"]}"#).unwrap();
    let rows = read_rows(&paths, 0.0).unwrap();
    assert!(!rows.published);
    assert!(rows.inactive_sources.contains("workspace-w1.md"));
}
