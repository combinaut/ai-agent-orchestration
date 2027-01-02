use super::*;

#[test]
fn codex_matches_the_end_of_the_latest_human_turn() {
    let event=br#"{"timestamp":"2027-01-01T00:00:01Z","type":"event_msg","payload":{"type":"user_message","message":"yes"}}"#;
    let end = br#"{"type":"event_msg","payload":{"type":"task_complete"}}"#;
    assert_eq!(last_prompt(event), Some((1_798_761_601, false)));
    assert_eq!(
        last_prompt(&[event.as_slice(), b"\n", end].concat()),
        Some((1_798_761_601, true))
    );
    assert!(!human("TODO CHECK still waiting?"));
}

#[test]
fn control_prompts_are_not_owner_turns() {
    for text in [
        "<cross-session-message from-name=\"orch\">\nworkers: WORKER DONE p2\n</cross-session-message>",
        "<agent-message from=\"worker\">tests are green</agent-message>",
        "<subagent_notification>done</subagent_notification>",
        "<task-notification><summary>Finished</summary></task-notification>",
        "<system-reminder>check</system-reminder>",
        "/loop 5m check PRs",
        "todo: TODO ANSWER owner=w1 id=todo-abc architect=Kit: Deploy? = Yes. No reply needed. [alert 1]",
        "orch inbox 0123456789abcdef0123456789abcdef",
        "Message Type: MESSAGE\nTask name: worker\nSender: lead\nPayload: done",
        "Still waiting on these questions? Take out what is done.",
    ] {
        assert!(!human(text), "{text}");
    }
}

#[test]
fn codex_machine_wake_preserves_a_completed_owner_prompt() {
    let events = br#"{"timestamp":"2027-01-01T00:00:01Z","type":"event_msg","payload":{"type":"user_message","message":"yes"}}
{"type":"event_msg","payload":{"type":"task_complete"}}
{"timestamp":"2027-01-01T00:00:03Z","type":"event_msg","payload":{"type":"user_message","message":"orch inbox abc"}}"#;
    assert_eq!(last_prompt(events), Some((1_798_761_601, true)));
}

#[test]
fn completed_user_items_use_the_first_text_block() {
    let event = br#"{"timestamp":"2027-01-01T00:00:01Z","type":"event_msg","payload":{"type":"item_completed","turn_id":"t","item":{"type":"UserMessage","id":"u","client_id":"c","content":[{"type":"text","text":"yes","text_elements":[]}]}}}"#;
    assert_eq!(last_prompt(event), Some((1_798_761_601, false)));
    let wake = String::from_utf8(event.to_vec())
        .unwrap()
        .replace("yes", "orch inbox abc");
    assert_eq!(last_prompt(wake.as_bytes()), None);
}
