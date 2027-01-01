use super::*;

#[test]
fn claude_finds_one_session_among_many_projects() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    for i in 0..1100 {
        let dir = home.path().join(format!("projects/{i}"));
        fs::create_dir_all(&dir).unwrap();
        (0..10).for_each(|j| {
            fs::write(dir.join(format!("{j}.jsonl")), "").unwrap();
        });
    }
    fs::write(home.path().join("projects/42/sid.jsonl"), line("here")).unwrap();
    assert_eq!(src.read(None, None).unwrap().page.items[0].text, "here");
}

#[test]
fn codex_finds_the_adjacent_day_among_many_rollouts() {
    let home = tempfile::tempdir().unwrap();
    let mut src = source(home.path(), Runtime::Codex);
    let sid = "01941f29-7c00-7000-8000-000000000000";
    src.binding.session = sid.into();
    let dir = home.path().join("sessions/2024/12/31");
    fs::create_dir_all(&dir).unwrap();
    for i in 0..10001 {
        fs::write(dir.join(format!("rollout-{i}.jsonl")), "").unwrap();
    }
    let file = dir.join(format!("rollout-date-{sid}.jsonl"));
    let row = json!({"type":"session_meta","payload":{"id":sid}});
    fs::write(file, format!("{row}\n")).unwrap();
    assert!(src.open().is_ok());
}

#[test]
fn user_markup_is_visible() {
    let mut record = chat::Record::new(0);
    record.claude(
        &json!({"type":"user","sessionId":"sid","message":{"content":"<xml/>"}}),
        "sid",
    );
    assert_eq!(record.items[0].text, "<xml/>");
}

#[test]
fn saved_output_in_a_block_hides_the_preview() {
    let mut record = chat::Record::new(0);
    let blocks = json!([
        {"type":"tool_result","content":[{"text":"<persisted-output>private"}]}]);
    record.claude(
        &json!({"type":"user","sessionId":"sid","message":{"content":blocks}}),
        "sid",
    );
    assert_eq!(record.items[0].text, "Output saved on Mac");
}

#[test]
fn oversized_identity_names_the_limit_without_showing_rows() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Codex);
    let dir = home.path().join("sessions");
    fs::create_dir_all(&dir).unwrap();
    let row = json!({"type":"session_meta","payload":{"id":"sid","data":"x".repeat(65536)}});
    fs::write(dir.join("rollout-date-sid.jsonl"), format!("{row}\n")).unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(page.items[0].kind, ChatKind::Gap);
    assert!(page.items[0].text.contains("64 KiB"));
}
