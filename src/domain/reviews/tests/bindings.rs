use super::*;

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

pub(super) fn altered(target: &str, change: impl Fn(&mut String, &mut Value)) -> Result<Proof> {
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
    for (field, replacement, reason) in [
        (r#""worker""#, r#""other""#, "worker_session differs"),
        ("0123456789abcdef", "other", "nonce differs"),
        (BASE, "other", "base differs"),
        ("acme", "other", "PR differs"),
        ("Sweep binding: ", "other", "line is missing"),
    ] {
        assert_reason(
            altered("v", |brief, _| *brief = brief.replace(field, replacement)),
            &Error::Binding(reason),
        );
    }
    assert_reason(
        altered("v", |brief, _| {
            *brief = brief.replace(&format!(r#""head":"{HEAD}""#), r#""head":"other""#);
        }),
        &Error::Binding("head differs"),
    );
    assert_reason(
        altered("v", |brief, _| {
            *brief = brief.replace("Sweep binding: {", r#"Sweep binding: {"sweep_index":0,"#);
        }),
        &Error::Binding("contains sweep job fields for a validator"),
    );
    assert_reason(
        altered("v", |brief, _| {
            *brief = brief.replace("Sweep binding: {", "Sweep binding: !");
        }),
        &Error::BindingJson("expected value at line 1 column 1".into()),
    );
}

#[test]
fn prompt_marker_matches_head_and_role() {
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
fn empty_record_accepts_empty_sweeps() {
    check(&empty_record(), |id| {
        let (brief, _) = exchange(id);
        vec![candidate(
            Source::Agy,
            agy_rows(&brief, &json!({"findings":[]})),
        )]
    })
    .unwrap();
}
