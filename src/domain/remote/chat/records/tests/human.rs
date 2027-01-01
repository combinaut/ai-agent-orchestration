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
