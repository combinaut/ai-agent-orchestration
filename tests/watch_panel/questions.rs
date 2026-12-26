use super::*;

#[test]
fn missing_chat_updates_pending_and_new_answers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root, "workspace-w1");
    open_question(root);
    run(root, "inbox");
    assert_eq!(answer(&path)["failure"], "a question is open in the pane");
    fs::write(
        root.join("herdr"),
        r#"#!/bin/sh
echo '{"result":{"agents":[]}}'
"#,
    )
    .unwrap();
    run(root, "todo");
    assert_missing_chat(&path);
    let second = queue(root, "workspace-w1", "second", "todo-def");
    assert_missing_chat(&second);
    retry(root);
    assert_missing_chat(&path);
    assert!(!root.join("messages").exists());
    peers(root);
    run(root, "todo");
    retry(root);
    assert_delivered_once(root, &path);
    assert_delivered_once(root, &second);
}

fn assert_delivered_once(root: &Path, path: &Path) {
    let row = answer(path);
    assert!(row["delivered_at"].is_number());
    assert!(row["failure"].is_null());
    let messages = fs::read_to_string(root.join("messages")).unwrap();
    let id = row["id"].as_str().unwrap();
    assert_eq!(
        messages
            .matches(&format!("TODO ANSWER owner=w1 id={id}"))
            .count(),
        1
    );
}

#[test]
fn delivery_errors_replace_question_reason() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root, "workspace-w1");
    let record = open_question(root);
    run(root, "inbox");
    fs::remove_file(record).unwrap();
    let herdr = root.join("herdr");
    let live = fs::read(&herdr).unwrap();
    fs::write(&herdr, "#!/bin/sh\necho rubbish\n").unwrap();
    retry(root);
    assert_eq!(answer(&path)["failure"], "cannot reach Herdr");
    fs::write(herdr, live).unwrap();
    fs::write(
        root.join(".claude/coordinator/watchers/bindings/architect-w1.json"),
        "{}",
    )
    .unwrap();
    retry(root);
    assert_eq!(
        answer(&path)["failure"],
        "delivery failed: invalid or stale peer binding"
    );
    assert!(answer(&path)["delivered_at"].is_null());
    assert!(!root.join("messages").exists());
}

fn retry(root: &Path) {
    let db = rusqlite::Connection::open(root.join("state.db")).unwrap();
    db.execute("UPDATE outbox SET due=0", []).unwrap();
    run(root, "inbox");
}

fn answer(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn assert_missing_chat(path: &Path) {
    let row = answer(path);
    assert_eq!(
        row["failure"],
        "no live architect. Answer kept for delivery when the chat returns"
    );
    assert_eq!(row["answer"], "Yes");
    assert!(row["delivered_at"].is_null());
}

#[test]
fn question_opens_between_queue_and_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root, "workspace-w1");
    let record = open_question(root);
    run(root, "todo");
    run(root, "inbox");
    assert!(!root.join("messages").exists());
    let queued: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(queued["delivered_at"].is_null());
    assert_eq!(queued["failure"], "a question is open in the pane");
    fs::remove_file(record).unwrap();
    run(root, "todo");
    assert!(path.exists());
    retry(root);
    let delivered: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(delivered["delivered_at"].is_number());
    assert_eq!(
        fs::read_to_string(root.join("messages"))
            .unwrap()
            .matches("TODO ANSWER")
            .count(),
        1
    );
}

#[test]
fn dead_chat_does_not_block_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root, "workspace-w1");
    let questions = root.join(".orch/state/questions");
    fs::create_dir_all(&questions).unwrap();
    fs::write(
        questions.join("p.json"),
        r#"{"pid":99999999,"session":"old","mark":1,"questions":["Deploy?"]}"#,
    )
    .unwrap();
    fs::write(root.join("herdr"), r#"#!/bin/sh
echo '{"result":{"agents":[{"agent":"claude","name":"Kit","workspace_id":"w1","pane_id":"p","agent_session":{"value":"new"},"tokens":{"role":"architect"}}]}}'
"#).unwrap();
    run(root, "inbox");
    let delivered: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(delivered["delivered_at"].is_number());
}

fn open_question(root: &Path) -> std::path::PathBuf {
    let questions = root.join(".orch/state/questions");
    fs::create_dir_all(&questions).unwrap();
    let pid = std::process::id();
    let sessions = root.join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    fs::write(
        sessions.join(format!("{pid}.json")),
        r#"{"sessionId":"sid","startedAt":1}"#,
    )
    .unwrap();
    let record = questions.join("p.json");
    fs::write(
        &record,
        json!({"pid":pid,"session":"sid","mark":1,"questions":["Deploy?"]}).to_string(),
    )
    .unwrap();
    fs::write(root.join("herdr"), r#"#!/bin/sh
echo '{"result":{"agents":[{"agent":"claude","name":"Kit","workspace_id":"w1","pane_id":"p","tokens":{"role":"architect"}}]}}'
"#).unwrap();
    record
}

#[test]
fn parked_wait_accepts_an_answer_and_drops_it_when_removed() {
    for remaining in ["", "\n## Waits on the user\n- (none)"] {
        check_parked_wait(remaining);
    }
}

fn check_parked_wait(remaining: &str) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let coord = root.join(".claude/coordinator");
    fs::create_dir_all(coord.join("status")).unwrap();
    fs::create_dir_all(coord.join("todo-answers")).unwrap();
    let status = coord.join("status/workspace-w1.md");
    let parked = "Paused: parked workspace=w1\n## Waits on the user";
    fs::write(&status, format!("{parked}\n- Deploy?")).unwrap();
    fs::write(
        root.join("herdr"),
        "#!/bin/sh\necho '{\"result\":{\"agents\":[]}}'",
    )
    .unwrap();
    fs::set_permissions(root.join("herdr"), fs::Permissions::from_mode(0o700)).unwrap();
    run(root, "todo");
    assert!(
        fs::read_to_string(coord.join("user-todo.md"))
            .unwrap()
            .contains("Deploy?")
    );
    let path = queue(root, "workspace-w1", "key", "todo-abc");
    assert_missing_chat(&path);
    fs::write(status, format!("Paused: parked workspace=w1{remaining}")).unwrap();
    run(root, "todo");
    assert!(!path.exists());
}
