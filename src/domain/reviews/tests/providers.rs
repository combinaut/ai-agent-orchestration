use super::bindings::{agy_candidate, agy_rows, exchange};
use super::*;
fn claude_refusals(brief: &str, answer: &Value) -> [(Source, String, Error); 4] {
    let prompt = json!({"role":"user","content":brief});
    let claude = json!({"type":"user","sessionId":"v","message":prompt});
    let tool = json!({"type":"assistant","sessionId":"v","message":{"role":"assistant","content":[{"type":"tool_use","name":"StructuredOutput","input":answer}]}});
    let mut last = tool.clone();
    last["message"]["content"][0]["input"]["verdicts"] = json!([]);
    [
        (
            Source::Claude,
            format!("{claude}\n{tool}\n{last}"),
            Error::NoVerdicts,
        ),
        (
            Source::Claude,
            format!("{claude}\n{tool}").replace(r#""sessionId":"v""#, r#""sessionId":"wrong""#),
            Error::WrongSession,
        ),
        (
            Source::Claude,
            format!("{claude}\n{tool}").replace("StructuredOutput", "other"),
            Error::Answer,
        ),
        (
            Source::Claude,
            format!(
                "{}\n{claude}\n{tool}",
                claude.to_string().replace("validator", "other")
            ),
            Error::Marker,
        ),
    ]
}
fn codex_refusals(brief: &str, answer: &Value) -> [(Source, String, Error); 6] {
    let user =
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":brief}});
    let reply = json!({"type":"response_item","payload":{"type":"message","role":"assistant","phase":"final_answer","content":answer.to_string()}});
    let invalid = |payload: Value| {
        let row = json!({"type":"response_item","payload":payload});
        (Source::Codex, format!("{user}\n{reply}\n{row}"), Error::Row)
    };
    let mut last = reply.clone();
    last["payload"]["content"] = json!(r#"{"verdicts":[]}"#);
    let mut non_user = user.clone();
    non_user["payload"]["role"] = json!("developer");
    [
        (
            Source::Codex,
            format!("{user}\n{reply}\n{last}"),
            Error::NoVerdicts,
        ),
        (Source::Codex, format!("{non_user}\n{reply}"), Error::Marker),
        (
            Source::Codex,
            format!(
                "{}\n{user}\n{reply}",
                user.to_string().replace("validator", "other")
            ),
            Error::Marker,
        ),
        (
            Source::Codex,
            format!("{user}\n{reply}").replace("final_answer", "commentary"),
            Error::Answer,
        ),
        invalid(Value::Null),
        invalid(json!([])),
    ]
}
fn check_rows(source: Source, rows: &str) -> Result<Proof> {
    check(&script(), |id| {
        if id == "v" {
            vec![candidate(source, rows.into())]
        } else {
            agy_candidate(id)
        }
    })
}
#[test]
fn prompt_and_answer_selection() {
    let (brief, answer) = exchange("v");
    let agy = agy_rows(&brief, &answer);
    let early = json!({"type":"USER_INPUT","content":"other"});
    let agy_cases = [
        (Source::Agy, format!("{early}\n{agy}"), Error::Marker),
        (Source::Agy, agy.replace("finish", "other"), Error::Answer),
    ];
    for (source, rows, reason) in claude_refusals(&brief, &answer)
        .into_iter()
        .chain(codex_refusals(&brief, &answer))
        .chain(agy_cases)
    {
        assert_reason(check_rows(source, &rows), &reason);
    }
    let mixed = json!({"type":"user","message":{"content":[{"text":5},{"text":format!("finalize-sweep validator {HEAD}")}]}});
    assert_reason(
        check(&manual(), |_| {
            vec![candidate(Source::Claude, mixed.to_string())]
        }),
        &Error::Row,
    );
}

#[test]
fn standalone_providers() {
    for (name, source) in [("claude", Source::Claude), ("codex", Source::Codex)] {
        let mut data = script();
        data["runtime"] = json!(name);
        check(&data, |id| standalone(source, id)).unwrap();
    }
}

pub(super) fn standalone(source: Source, id: &str) -> Vec<Candidate> {
    let (brief, answer) = exchange(id);
    let user = json!({"type":"message","role":"user","content":brief});
    let rows = if matches!(source, Source::Claude) {
        let block = json!({"type":"tool_use","name":"StructuredOutput","input":answer});
        vec![
            json!({"type":"user","sessionId":id,"message":user}),
            json!({"type":"assistant","sessionId":id,"message":{"role":"assistant","content":[block]}}),
        ]
    } else {
        let setup = json!({
            "type":"message","role":"user",
            "internal_chat_message_metadata_passthrough":{"content_item_kinds":["agents_md.instructions"]}
        });
        let reply = json!({"type":"message","role":"assistant","phase":"final_answer","content":answer.to_string()});
        [setup, user, reply]
            .map(|payload| json!({"type":"response_item","payload":payload}))
            .to_vec()
    };
    let text = rows
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    vec![candidate(source, text)]
}

#[test]
fn first_system_message_binds_the_agy_exchange() {
    let (brief, answer) = exchange("v");
    let first = json!({"type":"SYSTEM_MESSAGE","content":"unrelated"});
    let text = format!("{first}\n{}", agy_rows(&brief, &answer));
    assert_reason(check_rows(Source::Agy, &text), &Error::Marker);
}

#[test]
fn user_content_metadata_keeps_non_setup_messages() {
    for kinds in [json!([]), json!(["agents_md.instructions", "text"])] {
        let user = json!({"type":"response_item","payload":{"type":"message","role":"user","content":"prompt","internal_chat_message_metadata_passthrough":{"content_item_kinds":kinds}}});
        let result = messages::Exchange::parse(Source::Codex, &user.to_string(), "v").unwrap();
        assert_eq!(result.brief.as_deref(), Some("prompt"));
    }
}
