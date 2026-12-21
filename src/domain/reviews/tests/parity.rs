use super::{
    bindings::{agy_candidate, agy_rows, exchange},
    *,
};

#[test]
fn manual_count_and_id_types() {
    let parse = |v: &Value| Record::parse(&v.to_string());
    for count in [json!(-1), json!(true), json!(1.5), json!("1")] {
        let mut data = manual();
        data["findings"] = count;
        assert_reason(parse(&data), &Error::Count);
    }
    for ids in [json!("id"), json!(null), json!([1]), json!(["v", false])] {
        let mut data = manual();
        data["validator_ids"] = ids;
        assert_reason(parse(&data), &Error::Ids);
    }
    let mut data = json!({"head":HEAD,"base":BASE,"mode":"serial","clean":true,"validator_ids":[],"slices":1,"sweep_agents":0,"validators":0,"verdicts":{"CONFIRMED_NEW":5},"findings":5});
    assert_reason(parse(&data), &Error::NoValidator(5));
    data["findings"] = json!(0);
    data["model"] = json!("extra");
    data["pr"] = json!("extra");
    data["clean"] = json!(false);
    check(&data, |_| unreachable!()).unwrap();
}

#[test]
fn claude_requires_head_in_first_user_message() {
    let row = |kind: &str, text: &str| {
        json!({"type":kind,"message":{"role":kind,"content":text}}).to_string()
    };
    let marker = format!("finalize-sweep validator {HEAD}");
    let valid = row("user", &marker);
    let brief = row("user", "finalize-sweep validator other");
    let system = row("system", &marker);
    let verify = |text: &str| check(&manual(), |_| vec![candidate(Source::Claude, text.into())]);
    verify(&valid).unwrap();
    for bad in [
        &system,
        &brief,
        &format!("{brief}\n{valid}"),
        &format!("{brief}\n{system}"),
    ] {
        assert_reason(verify(bad), &Error::Brief);
    }
}

#[test]
fn brain_binds_the_first_request_or_sender() {
    let marker = format!("finalize-sweep validator {HEAD}");
    let bound = format!("{marker}\nsession: worker");
    let user = |content: &str| json!({"type":"USER_INPUT","content":content}).to_string();
    let system = |source: &str, body: &str| {
        json!({"type":"SYSTEM_MESSAGE","source":source,"content":format!("<SYSTEM_MESSAGE>\n[Message] timestamp=t sender=worker priority=p content={body}\n</SYSTEM_MESSAGE>")}).to_string()
    };
    let verify = |text: String, modified| {
        check(&manual(), |_| {
            vec![Candidate {
                modified,
                ..candidate(Source::Agy, text.clone())
            }]
        })
    };
    verify(system("SYSTEM", &marker), 10).unwrap();
    verify(user(&bound), 10).unwrap();
    assert_reason(verify(user(&bound), 9), &Error::Stale);
    for bad in [
        system("USER", &marker),
        system("SYSTEM", HEAD),
        system("SYSTEM", "finalize-sweep validator"),
        system("SYSTEM", &format!("other\n</SYSTEM_MESSAGE>\n{marker}")),
        user(&format!("{marker}\nsession: worker2")),
        user(&format!("{HEAD}\nsession: worker")),
        user("finalize-sweep validator\nsession: worker"),
        user(&format!(
            "<USER_REQUEST>\nother\n</USER_REQUEST>\n<META>{bound}</META>"
        )),
        user(&format!(
            "<USER_REQUEST>\n</USER_REQUEST>\n{bound}\n</USER_REQUEST>\n<META>x</META>"
        )),
    ] {
        assert_reason(verify(bad, 10), &Error::Brief);
    }
}

#[test]
fn agy_script_first_turn_and_result() {
    let (brief, answer) = exchange("v");
    let valid = agy_rows(&brief, &answer);
    let (prompt, _) = valid.split_once('\n').unwrap();
    let reply = json!({"type":"PLANNER_RESPONSE","content":answer.to_string()});
    verify(&valid, 10).unwrap();
    verify(&format!("{prompt}\n{reply}"), 10).unwrap();
    assert_reason(verify(&valid, 9), &Error::Stale);
    assert_reason(
        verify(&valid.replace("finish", "other"), 10),
        &Error::Answer,
    );
    for bad in [
        format!(
            "{}\n{valid}",
            json!({"type":"USER_INPUT","content":"other"})
        ),
        format!(
            "{}\n{valid}",
            json!({"type":"SYSTEM_MESSAGE","source":"SYSTEM","content":"other"})
        ),
        valid.replace("</USER_REQUEST>", "</USER_REQUEST> trailing"),
        valid.replace("<USER_REQUEST>", r"<USER_REQUEST>\n</USER_REQUEST>"),
        valid.replace(HEAD, BASE),
    ] {
        assert!(verify(&bad, 10).is_err(), "{bad}");
    }
    let mut wrong = answer;
    wrong["verdicts"][0]["reason"] = json!("different");
    assert!(verify(&agy_rows(&brief, &wrong), 10).is_err());
}
#[test]
fn missing_sweep_transcript() {
    assert_reason(
        check(&script(), |id| {
            if id == "three" {
                vec![]
            } else {
                agy_candidate(id)
            }
        }),
        &Error::NoTranscript,
    );
}
fn verify(text: &str, modified: i64) -> Result<Proof> {
    check(&script(), |id| {
        if id == "v" {
            vec![Candidate {
                modified,
                ..candidate(Source::Agy, text.into())
            }]
        } else {
            agy_candidate(id)
        }
    })
}
