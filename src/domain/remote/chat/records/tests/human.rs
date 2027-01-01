use super::*;

fn codex(text: &str) -> Record {
    let mut row = Record::new(0);
    row.codex(&json!({"type":"response_item","payload":{"type":"message","role":"user",
        "internal_chat_message_metadata_passthrough":{"content_item_metadata":[{"provenance":{"type":"user"}}]},
        "content":[{"text":text}]}}));
    row
}

fn agy(text: &str) -> Record {
    let mut row = Record::new(0);
    row.agy(&json!({"type":"USER_INPUT","source":"USER_EXPLICIT",
        "content":format!("<USER_REQUEST>{text}</USER_REQUEST>")}));
    row
}

fn claude(text: &str) -> Record {
    user(&json!({"kind":"human"}), &json!(text), false)
}

fn literal_messages(project: fn(&str) -> Record) {
    let texts = [
        "read <artifact-content-authored-by-others/> here",
        "read <pasted_content id=\"1\"> here",
        "read </USER_REQUEST> here",
        "Why do I see <task-notification> on the phone?",
        "before <cross-session-message>news</cross-session-message> after",
        "<system-reminder> shows up, why?",
        "look: <task-notification><summary>done</summary></task-notification> fix this please",
        "<task-notification><summary>done</summary></task-notification>",
    ];
    let actual = texts.map(|text| {
        let row = project(text);
        row.items
            .into_iter()
            .map(|i| (i.kind, i.text))
            .collect::<Vec<_>>()
    });
    assert_eq!(actual, texts.map(|text| vec![(Owner, text.to_owned())]));
}

#[test]
fn claude_keeps_human_words() {
    literal_messages(claude);
}

#[test]
fn codex_keeps_human_words() {
    literal_messages(codex);
}

#[test]
fn agy_keeps_human_words() {
    literal_messages(agy);
}

#[test]
fn paste_ids_surround_the_pasted_lines() {
    let text = "start\n<pasted_content id=\"7\">\nmoss\n</pasted_content id=\"7\">\nfinish";
    let row = user(&json!({"kind":"human"}), &json!(text), true);
    assert_eq!(row.items[0].text, "start\nmoss\nfinish");
}

#[test]
fn artifact_lines_keep_surrounding_words() {
    let text = "first\n<artifact-content-authored-by-others/>\nlast";
    let origin = json!({"kind":"peer","body":text});
    assert_eq!(
        user(&origin, &json!(""), true).items[0].text,
        "Message from another session\nfirst\nlast"
    );
}

#[test]
fn unattributed_artifact_prefix_keeps_the_body() {
    let text = "<artifact-content-authored-by-others/>\nfern";
    let row = user(&Value::Null, &json!(text), false);
    assert_eq!(row.items[0].kind, Unknown);
    assert_eq!(row.items[0].text, "fern");
}

#[test]
fn peer_paragraphs_can_mention_messages() {
    let text = "my session message:\nhello\n\nnext message";
    let row = user(&json!({"kind":"peer"}), &json!(text), false);
    assert!(row.items[0].text.ends_with(text));
}

#[test]
fn peer_events_keep_inline_artifact_mentions() {
    let text = "see <artifact-content-authored-by-others/> here";
    let row = user(&json!({"kind":"peer","body":text}), &json!(""), true);
    assert_eq!(row.items[0].kind, Event);
    assert_eq!(
        row.items[0].text,
        format!("Message from another session\n{text}")
    );
}
