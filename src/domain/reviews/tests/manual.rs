use super::*;

#[test]
fn manual_checks_every_listed_validator() {
    let mut data = manual();
    assert_reason(check(&data, |_| vec![]), &Error::NoTranscript);
    data["validator_ids"] = json!([]);
    assert!(check(&data, |_| unreachable!()).is_ok());
    data["findings"] = json!(1);
    assert_reason(check(&data, |_| unreachable!()), &Error::NoValidator(1));
    data["validator_ids"] = json!(["bad/path"]);
    assert_reason(check(&data, |_| unreachable!()), &Error::AgentId);
}

fn manual_cases() -> [(Source, String, Option<Error>); 7] {
    let brief = format!("finalize-sweep validator {HEAD}");
    let claude = json!({"type":"user","message":{"content":[{"text":brief}]}}).to_string();
    let wrong = json!({"type":"user","message":{"content":"other"}}).to_string();
    let system = format!(
        "<SYSTEM_MESSAGE>\n[Message] timestamp=t sender=worker priority=p content={brief}\n</SYSTEM_MESSAGE>"
    );
    let system_row =
        |body: &str| json!({"type":"SYSTEM_MESSAGE","source":"SYSTEM","content":body}).to_string();
    let user = json!({"type":"USER_INPUT","content":format!("{brief}\nsession: worker")});
    [
        (Source::Claude, claude.clone(), None),
        (
            Source::Claude,
            format!("{wrong}\n{claude}"),
            Some(Error::Brief),
        ),
        (
            Source::Conversation,
            format!("{brief}\nsession: worker2"),
            Some(Error::Brief),
        ),
        (Source::Agy, system_row(&system), None),
        (
            Source::Agy,
            system_row(&system.replace("worker", "other")),
            Some(Error::Brief),
        ),
        (Source::Agy, user.to_string(), None),
        (Source::Agy, "[]".into(), Some(Error::Row)),
    ]
}

#[test]
fn manual_bindings() {
    for (source, text, reason) in manual_cases() {
        let result = check(&manual(), |_| vec![candidate(source, text.clone())]);
        if let Some(reason) = reason {
            assert_reason(result, &reason);
        } else {
            result.unwrap();
        }
    }
    codex_bindings();
}

fn codex_bindings() {
    let mut data = manual();
    for (id, ok) in [
        ("/root/finalize_sweep_validator_aaaaaaaaaaaa", true),
        ("/root/finalize_sweep_validator_bbbbbbbbbbbb", false),
    ] {
        data["validator_ids"] = json!([id]);
        let result = check(&data, |_| vec![candidate(Source::Codex, String::new())]);
        if ok {
            result.unwrap();
        } else {
            assert_reason(result, &Error::Brief);
        }
    }
}

#[test]
fn envelope_ends_at_first_close() {
    let valid = "<USER_REQUEST>\nbrief\n</USER_REQUEST>";
    for tail in ["", " \n<EXTRA>abc</EXTRA> \r\n", "\n<X></X>\n<Y_2></Y_2>"] {
        assert_eq!(agy::request(&format!("{valid}{tail}")), "brief");
    }
    for tail in [
        "later",
        "\n</USER_REQUEST>",
        "\n<TAG>open",
        "\n<bad></bad>",
        "\n</USER_REQUEST>\n<X></X>",
    ] {
        assert_eq!(agy::request(&format!("{valid}{tail}")), "");
    }
    for raw in [
        "<USER_REQUEST>\n</USER_REQUEST>\nbrief\n</USER_REQUEST>",
        "<USER_REQUEST>brief\n</USER_REQUEST>",
        "<USER_REQUEST>\nbrief",
    ] {
        assert_eq!(agy::request(raw), "");
    }
}

#[test]
fn manual_message_and_task_bindings() {
    let body = format!(
        "<SYSTEM_MESSAGE>\n[Message] timestamp=t sender=worker priority=p content=finalize-sweep validator {HEAD}"
    );
    for (source, suffix) in [
        ("USER", ""),
        ("SYSTEM", "\n[Message] timestamp=t sender=other"),
        ("SYSTEM", "\n</SYSTEM_MESSAGE>"),
    ] {
        let row = json!({"type":"SYSTEM_MESSAGE","source":source,"content":format!("{body}{suffix}\n</SYSTEM_MESSAGE>")});
        assert_reason(
            check(&manual(), |_| vec![candidate(Source::Agy, row.to_string())]),
            &Error::Brief,
        );
    }
}
