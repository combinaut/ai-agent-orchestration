use super::bindings::{agy_candidate, altered};
use super::*;
use std::fmt::Write;

#[test]
fn decisions_match_initial_and_final_messages() {
    assert_reason(
        altered("v", |brief, _| {
            *brief = brief.replace(r#""line":1"#, r#""line":2"#);
        }),
        &Error::FindingMismatch("F".into()),
    );
    for (field, bad) in [("reason", "no"), ("verdict", "FALSE"), ("class", "nit")] {
        assert_reason(
            altered("v", |_, answer| answer["verdicts"][0][field] = json!(bad)),
            &Error::Decision("F".into()),
        );
    }
    assert_reason(
        altered("v", |_, answer| answer["verdicts"][0]["id"] = json!("X")),
        &Error::UnknownId("X".into()),
    );
    assert_reason(
        altered("v", |_, answer| answer["verdicts"] = json!([])),
        &Error::NoVerdicts,
    );
}

#[test]
fn verdicts_cover_each_assignment_once() {
    for verdict in ["CONFIRMED_NEW", "FALSE"] {
        assert_reason(
            altered("v", |_, answer| {
                let mut extra = answer["verdicts"][0].clone();
                extra["verdict"] = json!(verdict);
                answer["verdicts"].as_array_mut().unwrap().push(extra);
            }),
            &Error::Unassigned("F".into()),
        );
    }
    for (id, reason) in [("F", Error::RepeatedDescription), ("G", Error::Pending)] {
        assert_reason(
            altered("v", |brief, _| {
                let mut extra = script()["items"][0].clone();
                extra["id"] = json!(id);
                brief.pop();
                write!(brief, ",{extra}]").unwrap();
            }),
            &reason,
        );
    }
}

#[test]
fn complete_validator_coverage() {
    let mut data = script();
    data["validator_ids"] = json!(["v", "w"]);
    data["validators"] = json!(2);
    assert_reason(
        check(&data, agy_candidate),
        &Error::AlreadyJudged("F".into()),
    );
    let mut data = script();
    data["items"] = json!([data["items"][0], data["items"][0]]);
    data["findings"] = json!(2);
    data["verdicts"]["CONFIRMED_NEW"] = json!(2);
    data["open_fix"] = json!(2);
    assert_reason(
        Record::parse(&data.to_string()),
        &Error::DuplicateFinding("F".into()),
    );
    data["items"][1]["id"] = json!("G");
    data["items"][1]["line"] = json!(8);
    assert_reason(check(&data, agy_candidate), &Error::Unjudged);
}
