use super::*;
use std::fmt::Write;
pub(super) fn exchange(id: &str) -> (String, Value) {
    let record = script();
    let f = &record["items"][0];
    let mut binding = json!({"worker_session":"worker","head":HEAD,"base":BASE,"nonce":record["run_nonce"],"pr":record["pr"]});
    if id == "v" {
        (
            format!(
                "role\nfinalize-sweep validator {HEAD}\nSweep binding: {binding}\n--- Findings ---\n[{f}]"
            ),
            json!({"verdicts":[f]}),
        )
    } else {
        binding["sweep_agents"] = json!(3);
        binding["sweep_index"] = json!(
            ["one", "two", "three"]
                .iter()
                .position(|&s| s == id)
                .unwrap()
        );
        let findings = if id == "one" { json!([f]) } else { json!([]) };
        (
            format!("role\nfinalize-sweep sweep agent {HEAD}\nSweep binding: {binding}"),
            json!({"findings":findings}),
        )
    }
}

pub(super) fn agy_rows(brief: &str, answer: &Value) -> String {
    let user = json!({"type":"USER_INPUT","content":format!("<USER_REQUEST>\n{brief}\n</USER_REQUEST>\n<META>ok</META>")});
    let reply = json!({"type":"PLANNER_RESPONSE","tool_calls":[{"name":"finish","args":answer}]});
    format!("{user}\n{reply}")
}

fn altered(target: &str, change: impl Fn(&mut String, &mut Value)) -> Result<Proof> {
    check(&script(), |id| {
        let (mut brief, mut answer) = exchange(id);
        if id == target {
            change(&mut brief, &mut answer);
        }
        vec![candidate(Source::Agy, agy_rows(&brief, &answer))]
    })
}

#[test]
fn binding_matches_entire_run() {
    altered("v", |_, _| {}).unwrap();
    for field in ["worker", "0123456789abcdef", BASE, "acme"] {
        assert_reason(
            altered("v", |brief, _| *brief = brief.replace(field, "other")),
            &Error::Binding,
        );
    }
    for field in [HEAD, "validator"] {
        assert_reason(
            altered("v", |brief, _| *brief = brief.replace(field, "other")),
            &Error::Marker,
        );
    }
}

#[test]
fn jobs_cover_manifest_once() {
    for (from, to, reason) in [
        (
            r#""sweep_agents":3"#,
            r#""sweep_agents":4"#,
            Error::JobCount,
        ),
        (r#""sweep_index":1"#, r#""sweep_index":3"#, Error::JobIndex),
        (
            r#""sweep_index":1"#,
            r#""sweep_index":0"#,
            Error::RepeatedJob,
        ),
    ] {
        assert_reason(
            altered("two", |brief, _| *brief = brief.replace(from, to)),
            &reason,
        );
    }
    assert_reason(
        altered("two", |_, answer| {
            answer["findings"] = json!([{"file":"b","line":5,"category":"bug","summary":"extra"}]);
        }),
        &Error::SweepMismatch,
    );
    assert_reason(
        altered("one", |_, answer| answer["findings"][0]["line"] = json!(4)),
        &Error::SweepMismatch,
    );
    assert_reason(
        check(&empty_record(), agy_candidate),
        &Error::UnexpectedFindings,
    );
}

fn empty_record() -> Value {
    let mut data = script();
    for (key, value) in [
        ("validators", json!(0)),
        ("validator_ids", json!([])),
        ("findings", json!(0)),
        ("items", json!([])),
        ("verdicts", json!({})),
        ("open_fix", json!(0)),
    ] {
        data[key] = value;
    }
    data
}

pub(super) fn agy_candidate(id: &str) -> Vec<Candidate> {
    let (brief, answer) = exchange(if id == "w" { "v" } else { id });
    vec![candidate(Source::Agy, agy_rows(&brief, &answer))]
}

#[test]
fn decisions_match_initial_and_final_messages() {
    assert_reason(
        altered("v", |brief, _| {
            *brief = brief.replace(r#""line":1"#, r#""line":2"#);
        }),
        &Error::Description,
    );
    for (field, bad) in [("reason", "no"), ("verdict", "FALSE"), ("class", "nit")] {
        assert_reason(
            altered("v", |_, answer| answer["verdicts"][0][field] = json!(bad)),
            &Error::Decision,
        );
    }
    assert_reason(
        altered("v", |_, answer| answer["verdicts"][0]["id"] = json!("X")),
        &Error::UnknownId,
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
            &Error::Unassigned,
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
    assert_reason(check(&data, agy_candidate), &Error::AlreadyJudged);
    let mut data = script();
    data["items"] = json!([data["items"][0], data["items"][0]]);
    data["findings"] = json!(2);
    data["verdicts"]["CONFIRMED_NEW"] = json!(2);
    data["open_fix"] = json!(2);
    assert_reason(Record::parse(&data.to_string()), &Error::DuplicateFinding);
    data["items"][1]["id"] = json!("G");
    data["items"][1]["line"] = json!(8);
    assert_reason(check(&data, agy_candidate), &Error::Unjudged);
}
