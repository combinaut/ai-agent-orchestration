use super::*;

#[test]
fn large_pictures_keep_clean_words_and_offsets_on_both_pages() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sid.jsonl");
    let image = json!({"type":"image","source":{"type":"base64","data":"A".repeat(200_000)}});
    let path = format!("{}/notes", home.path().display());
    let row = json!({"type":"user","sessionId":"sid","origin":{"kind":"human"},
        "message":{"content":[{"type":"text","text":path},image,image,
        {"type":"text","text":"password=example"},image]}});
    let first = line("before");
    let log = format!("{first}{row}\n");
    fs::write(&file, &log).unwrap();
    let live = src.read(None, None).unwrap().page;
    assert_owner_message(&live.items);
    assert_eq!(live.items[0].id, format!("{}-0", first.len()));
    fs::write(file, format!("{log}{}", line("after"))).unwrap();
    let last = src.read(None, None).unwrap().page;
    assert_eq!(last.items.len(), 1);
    assert_eq!(last.items[0].id, format!("{}-0", log.len()));
    let older = src.read(last.before.as_deref(), None).unwrap().page;
    assert_eq!(older.items, live.items);
    let start = src.read(older.before.as_deref(), None).unwrap().page;
    assert_eq!(start.items.len(), 1);
    assert_eq!(start.items[0].text, "before");
    assert!(start.before.is_none());
}

#[test]
fn codex_pictures_stay_in_messages_and_tool_output() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Codex);
    let dir = home.path().join("sessions/2026/11/19");
    fs::create_dir_all(&dir).unwrap();
    let header = json!({"type":"session_meta","payload":{"id":"sid"}});
    for size in [200_000, 4] {
        check_codex(&dir, &src, &header, size);
    }
}

fn check_codex(dir: &std::path::Path, src: &Source, header: &serde_json::Value, size: usize) {
    let image = json!({"type":"input_image","image_url":format!("data:image/png;base64,{}","B".repeat(size))});
    let words = json!({"type":"input_text","text":"here"});
    let file = json!({"type":"input_file","filename":"Guide.pdf","file_data":"A".repeat(size)});
    let message = json!({"type":"message","role":"user","content":[file,image]});
    let output = json!({"type":"function_call_output","call_id":"id","output":[words,image]});
    for payload in [message, output] {
        let row = json!({"type":"response_item","payload":payload});
        fs::write(
            dir.join("rollout-date-sid.jsonl"),
            format!("{header}\n{row}\n"),
        )
        .unwrap();
        let page = src.read(None, None).unwrap().page;
        let picture = page.items.last().unwrap();
        assert_picture(picture);
        if payload["type"] == "message" {
            assert_eq!(page.items.len(), 2);
            assert_eq!(page.items[0].attachment, Some(chat::Attachment::File));
            assert_eq!(page.items[0].text, "Guide.pdf");
            continue;
        }
        assert_eq!(page.items[0].text, "here");
        assert_eq!(picture.kind, ChatKind::Output);
        assert!(picture.call.is_some());
        assert_eq!(picture.call, page.items[0].call);
    }
}

#[test]
fn claude_picture_output_keeps_the_tool_call() {
    let mut row = chat::Record::new(0);
    let result = json!({"type":"tool_result","tool_use_id":"id","content":[
        {"type":"text","text":"here"},{"type":"image","source":{"data":"abc"}}]});
    row.claude(
        &json!({"sessionId":"sid","type":"user","message":{"content":[result]}}),
        "sid",
    );
    assert_eq!(row.items[0].text, "here");
    assert_picture(&row.items[1]);
    assert_eq!(row.items[1].kind, ChatKind::Output);
    assert_eq!(row.items[1].call, row.items[0].call);
}

#[test]
fn bad_records_explain_why_the_message_is_missing() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sid.jsonl");
    for (log, expected) in [
        ("{\n".to_owned(), "This message could not be read"),
        (
            format!("{{\"data\":\"{}\\z\"}}\n", "x".repeat(100_000)),
            "This message could not be read",
        ),
        (
            line(&"x".repeat(200_000)),
            "A message is too large to show here",
        ),
    ] {
        fs::write(&path, log).unwrap();
        let page = src.read(None, None).unwrap().page;
        assert_eq!(page.items[0].text, expected);
    }
}

#[test]
fn picture_over_the_record_limit_keeps_history_reachable() {
    use std::io::{Read, Write};
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let mut file = fs::File::create(dir.join("sid.jsonl")).unwrap();
    let prefix = line("before");
    file.write_all(prefix.as_bytes()).unwrap();
    file.write_all(br#"{"sessionId":"sid","type":"user","message":{"content":[{"type":"image","source":{"data":""#).unwrap();
    std::io::copy(&mut std::io::repeat(b'A').take(24 * 1024 * 1024), &mut file).unwrap();
    file.write_all(b"\"}}]}}\n").unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(page.items[0].text, "A message is too large to show here");
    let older = src.read(page.before.as_deref(), None).unwrap().page;
    assert_eq!(older.items[0].text, "before");
}

#[test]
fn repeated_picture_in_claude_tool_metadata_appears_once() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let data = "A".repeat(150_000);
    let result = json!({"type":"tool_result","tool_use_id":"id","content":[
        {"type":"text","text":"here"},{"type":"image","source":{"data":data}}]});
    let row = json!({"sessionId":"sid","type":"user","message":{"content":[result]},
        "toolUseResult":{"type":"image","file":{"base64":data}}});
    fs::write(dir.join("sid.jsonl"), format!("{row}\n")).unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].text, "here");
    assert_picture(&page.items[1]);
    assert_eq!(page.items[1].kind, ChatKind::Output);
    assert_eq!(page.items[1].call, page.items[0].call);
}

#[test]
fn repeated_picture_in_codex_event_is_ignored() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Codex);
    let dir = home.path().join("sessions/2026/11/19");
    fs::create_dir_all(&dir).unwrap();
    let header = json!({"type":"session_meta","payload":{"id":"sid"}});
    let url = format!("data:image/png;base64,{}", "B".repeat(200_000));
    let row = json!({"type":"event_msg","payload":{"type":"user_message","images":[url,url]}});
    fs::write(
        dir.join("rollout-date-sid.jsonl"),
        format!("{header}\n{row}\n"),
    )
    .unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(page.items, []);
}

fn assert_owner_message(items: &[chat::ChatItem]) {
    let words: Vec<_> = items.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(
        words,
        [
            "~/notes",
            "Picture",
            "Picture",
            "password=[hidden]",
            "Picture"
        ]
    );
    assert!(items.iter().all(|i| i.kind == ChatKind::Owner));
    for index in [1, 2, 4] {
        assert_picture(&items[index]);
    }
}

fn assert_picture(item: &chat::ChatItem) {
    assert_eq!(item.attachment, Some(chat::Attachment::Picture));
    assert_eq!(item.text, "Picture");
}
