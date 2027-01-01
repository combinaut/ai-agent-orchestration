use super::{ChatKind::*, Record, Value};
use serde_json::json;

fn user(origin: &Value, content: &Value, meta: bool) -> Record {
    let mut row = Record::new(0);
    row.claude(
        &json!({"sessionId":"s","type":"user","origin":origin,"isMeta":meta,
        "message":{"content":content}}),
        "s",
    );
    row
}

#[test]
fn human_text_and_queued_prompts_are_owner_words() {
    let human = json!({"kind":"human"});
    let blocks = json!([{"type":"text","text":"Hello"}]);
    assert_eq!(user(&human, &blocks, false).items[0].kind, Owner);
    let mut row = Record::new(0);
    let queued = json!({"sessionId":"s","type":"attachment","attachment":{
        "type":"queued_command","origin":human,"prompt":"Hello"}});
    row.claude(&queued, "s");
    assert_eq!(row.items[0].kind, Owner);
    assert_eq!(row.items[0].text, "Hello");
    assert_eq!(user(&Value::Null, &json!("notes"), true).items, vec![]);
}

#[test]
fn peer_origin_selects_the_body_even_on_meta_rows() {
    let origin = json!({"kind":"peer","name":"Scout","body":"DB_PASS=demo"});
    let row = user(&origin, &json!("advice"), true);
    assert_eq!(row.items[0].kind, Event);
    assert_eq!(row.items[0].text, "Message from Scout\nDB_PASS=[hidden]");
}

#[test]
fn machine_envelopes_exclude_ids_and_advice() {
    for (text, expected) in [
        (
            "advice <cross-session-message from-name=\"bot\">news</cross-session-message> advice",
            "Message from another session\nnews",
        ),
        (
            "<task-notification>\n<task-id>123</task-id><summary>Monitor event: build</summary><event>done</event></task-notification> advice",
            "Monitor event: build\ndone",
        ),
        (
            "<task-notification><status>ok</status><summary>password=demo</summary><result>ready</result></task-notification>",
            "password=[hidden]\nready",
        ),
        (
            "<task-notification><summary>Finished</summary></task-notification> advice",
            "Finished",
        ),
    ] {
        let row = user(&Value::Null, &json!(text), false);
        assert_eq!(row.items[0].kind, Event);
        assert_eq!(row.items[0].text, expected);
    }
}

#[test]
fn broken_wrappers_never_reach_the_phone() {
    for text in [
        "<task-notification><task-id>123",
        "before <cross-session-message",
        "<TASK-NOTIFICATION ><summary>x</summary>",
        "<cross-session-message>oops",
        "<task-notification><summary><cross-session-message</summary>",
    ] {
        let row = user(&Value::Null, &json!(text), false);
        assert_eq!(row.items[0].kind, Event);
        assert!(!row.items[0].text.contains('<'));
    }
    let mut row = Record::new(0);
    row.output_text("log <task-\x1b[31mnotification>", &Value::Null);
    assert!(!row.items[0].text.contains("<task-notification>"));
}

#[test]
fn codex_uses_provenance_per_block() {
    let mut row = Record::new(0);
    row.codex(&json!({"type":"response_item","payload":{"type":"message","role":"user",
        "internal_chat_message_metadata_passthrough":{"content_item_metadata":[{"provenance":{"type":"user"}}]},
        "content":[{"text":"hello"},{"text":"unknown"},{"text":"<cross-session-message>hi</cross-session-message>"}]}}));
    assert_eq!(
        row.items.iter().map(|i| i.kind).collect::<Vec<_>>(),
        [Owner, Unknown, Event]
    );
}

#[test]
fn agy_requires_an_explicit_source() {
    let mut row = Record::new(0);
    for source in ["USER_EXPLICIT", ""] {
        row.agy(&json!({"type":"USER_INPUT","source":source,"content":"<USER_REQUEST>hello</USER_REQUEST>"}));
    }
    assert_eq!(row.items[0].kind, Owner);
    assert_eq!(row.items[1].kind, Unknown);
}

#[test]
fn truncated_output_ends_in_a_gap() {
    for n in [64, 65] {
        let mut row = Record::new(0);
        row.output(&Value::Array(vec![json!({"text":"ok"}); n]), &Value::Null);
        assert_eq!(row.items.len(), n);
        assert_eq!(row.items[n - 1].kind, if n == 64 { Output } else { Gap });
    }
}

#[test]
fn task_origin_extracts_only_the_event_even_in_a_queued_prompt() {
    let mut row = Record::new(0);
    let prompt = "<task-notification>\n<task-id>x</task-id>\n<summary>Monitor event: tests</summary>\n<event>ok</event>\n</task-notification>\nAdvice";
    row.claude(
        &json!({"type":"attachment","sessionId":"s","attachment":{"type":"queued_command",
        "prompt":prompt,"origin":{"kind":"task-notification"}}}),
        "s",
    );
    assert_eq!(row.items[0].text, "Monitor event: tests\nok");
    let fallback = user(
        &json!({"kind":"task-notification"}),
        &json!("unstructured"),
        false,
    );
    assert_eq!(fallback.items[0].kind, Event);
}

#[test]
fn a_tag_in_one_block_preserves_neighbouring_blocks() {
    let blocks = json!([{"type":"text","text":"<cross-session-message>hi</cross-session-message>"},{"type":"text","text":"hello"}]);
    let row = user(&Value::Null, &blocks, false);
    assert_eq!(row.items.len(), 2);
    assert_eq!(row.items[1].text, "hello");
}

#[test]
fn planner_and_codex_lists_mark_omissions() {
    let blocks = vec![json!({"type":"text","text":"step"}); 65];
    let mut row = Record::new(0);
    row.codex(&json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":blocks}}));
    assert_eq!(row.items[64].kind, Gap);
    let mut row = Record::new(0);
    row.agy(&json!({"type":"PLANNER_RESPONSE","content":blocks,"tool_calls":vec![json!({"name":"read"});65]}));
    assert_eq!(row.items[64].kind, Gap);
    assert_eq!(row.items[129].kind, Gap);
}
