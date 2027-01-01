use super::*;

#[test]
fn queued_messages_match_one_delivery_and_keep_their_id() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path(), Runtime::Claude);
    let folder = dir.path().join("projects/a");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("sid.jsonl");
    let queued = json!({"type":"attachment","sessionId":"sid","attachment":{
        "type":"queued_command","origin":{"kind":"human"},"prompt":"go"}});
    let sent = json!({"type":"user","sessionId":"sid","origin":{"kind":"human"},"message":{"content":"go"}});
    fs::write(&file, format!("{queued}\n")).unwrap();
    let initial = src.read(None, None).unwrap().page;
    fs::write(&file, format!("{queued}\n{sent}\n{sent}\n")).unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0], initial.items[0]);
    assert_ne!(page.items[0].id, page.items[1].id);
    fs::write(&file, format!("{queued}\n{queued}\n")).unwrap();
    let pending = src.read(None, None).unwrap().page;
    assert_eq!(pending.items.len(), 2);
    fs::write(&file, format!("{queued}\n{queued}\n{sent}\n")).unwrap();
    assert_eq!(src.read(None, None).unwrap().page.items, pending.items);
}

#[test]
fn history_reserves_space_for_the_envelope_at_the_byte_limit() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path(), Runtime::Claude);
    let folder = dir.path().join("projects/a");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("sid.jsonl");
    let mut row = chat::Record::new(0);
    row.claude(&serde_json::from_str(&line("x")).unwrap(), "sid");
    let max = 127 * 1024 + 1 - serde_json::to_vec(&row.items).unwrap().len();
    for size in [max, max + 1] {
        let data = line(&"x".repeat(size));
        fs::write(&file, &data).unwrap();
        let latest = src.read(None, None).unwrap();
        let cursor = format!("{}:{}", latest.page.generation, data.len());
        let page = src.read(Some(&cursor), None).unwrap().page;
        assert_eq!(
            page.items[0].kind,
            if size == max {
                ChatKind::Agent
            } else {
                ChatKind::Gap
            }
        );
        assert!(serde_json::to_vec(&page).unwrap().len() < 128 * 1024);
    }
}

#[test]
fn commands_and_output_use_the_running_users_home() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path(), Runtime::Claude);
    let folder = dir.path().join("projects/a");
    fs::create_dir_all(&folder).unwrap();
    let path = format!("{}/.orch/reports/log", dir.path().display());
    let row = json!({"type":"assistant","sessionId":"sid","message":{"content":[
        {"type":"tool_use","name":"Bash","input":{"command":format!("cat {path}")}},
        {"type":"tool_result","content":path}
    ]}});
    fs::write(folder.join("sid.jsonl"), format!("{row}\n")).unwrap();
    let items = src.read(None, None).unwrap().page.items;
    assert_eq!(items[0].kind, ChatKind::Command);
    assert_eq!(items[0].text, "cat ~/.orch/reports/log");
    assert_eq!(items[1].kind, ChatKind::Output);
    assert_eq!(items[1].text, "~/.orch/reports/log");
}

#[test]
fn documents_keep_their_name_and_literal_picture_stays_text() {
    let mut row = chat::Record::new(0);
    let blocks = json!([{"type":"text","text":"Picture"},{"type":"document","title":"Map.pdf","source":{"data":"abc"}},{"type":"file"}]);
    row.claude(&json!({"sessionId":"sid","type":"user","origin":{"kind":"human"},"message":{"content":blocks}}),"sid");
    let items = serde_json::to_value(row.items).unwrap();
    assert_eq!(items[0]["text"], "Picture");
    assert!(items[0].get("attachment").is_none());
    assert_eq!(items[1]["attachment"], "File");
    assert_eq!(items[1]["text"], "Map.pdf");
    assert_eq!(items[2]["attachment"], "File");
    assert_eq!(items[2]["text"], "");
}

#[test]
fn codex_file_output_keeps_the_call_and_clean_name() {
    let mut row = chat::Record::new(0);
    row.home = "/Users/test".into();
    let output = json!([{"type":"input_file","filename":"/Users/test/Map.pdf","file_data":"abc"}]);
    row.codex(&json!({"type":"response_item","payload":{"type":"function_call_output","call_id":"id","output":output}}));
    let items = serde_json::to_value(row.items).unwrap();
    assert_eq!(items[0]["attachment"], "File");
    assert_eq!(items[0]["text"], "~/Map.pdf");
    assert!(items[0]["call"].is_string());
}
