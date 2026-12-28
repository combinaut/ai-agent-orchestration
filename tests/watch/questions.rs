use super::*;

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

#[test]
fn ask_shell_does_not_delay_worker_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let signals = root.join(".claude/coordinator/worker-signals");
    fs::create_dir_all(&signals).unwrap();
    let id = "signal-0123456789abcdef0123456789abcdef";
    let record = serde_json::json!({"id":id,"kind":"question","owner":"w1","workspace":"w2","pane":"p1","deadline":4_000_000_000_i64});
    fs::write(signals.join(format!("{id}.json")), record.to_string()).unwrap();
    sender(
        root,
        r#"case "$1" in
agent) echo '{"result":{"agents":[{"name":"task","pane_id":"p1","workspace_id":"w2","agent_status":"idle"}]}}';;
workspace) echo '{"result":{"workspaces":[{"workspace_id":"w2","tokens":{"owner":"w1"}}]}}';;
pane) echo '1 shell still running';;
esac"#,
    );
    fs::rename(root.join("codex"), root.join("herdr")).unwrap();
    run(root, "workers");
    let db = Connection::open(root.join("state.db")).unwrap();
    db.execute(
        "UPDATE scans SET data=json_set(data,'$.since.\"wait:p1:w1:null\"',1) WHERE mode='workers'",
        [],
    )
    .unwrap();
    run(root, "workers");
    let events = fs::read_to_string(root.join("workers.alerts")).unwrap();
    assert!(events.contains("WORKER QUESTION p1"), "{events}");
    assert!(events.contains("WORKER WAITING task"), "{events}");
}

#[test]
fn paused_architect_is_exempt_from_idle_alerts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let status = root.join(".claude/coordinator/status");
    fs::create_dir_all(&status).unwrap();
    fs::write(status.join("workspace-w1.md"), "Paused: user request").unwrap();
    sender(
        root,
        r#"case "$1" in
agent) echo '{"result":{"agents":[{"name":"plum","pane_id":"p1","workspace_id":"w1","agent_status":"idle","tokens":{"role":"architect"}}]}}';;
workspace) echo '{"result":{"workspaces":[{"workspace_id":"w1"}]}}';;
esac"#,
    );
    fs::rename(root.join("codex"), root.join("herdr")).unwrap();
    for paused in [true, false] {
        if !paused {
            fs::write(status.join("workspace-w1.md"), "Active").unwrap();
        }
        let out = watch(root, "workers")
            .env("ORCH_ARCHITECT_IDLE_S", "0")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let alerts = fs::read_to_string(root.join("workers.alerts")).unwrap_or_default();
        assert_eq!(alerts.contains("ARCHITECT IDLE"), !paused, "{alerts}");
    }
}
