use super::*;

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
    let db = rusqlite::Connection::open(root.join("state.db")).unwrap();
    db.execute("UPDATE outbox SET due=0", []).unwrap();
    run(root, "inbox");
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
