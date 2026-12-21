use super::{
    bindings::{agy_candidate, agy_rows, exchange},
    *,
};

fn blank() -> Value {
    let mut data = script();
    for key in ["items", "validator_ids"] {
        data[key] = json!([]);
    }
    for key in ["open_fix", "validators", "findings"] {
        data[key] = json!(0);
    }
    data["verdicts"] = json!({});
    data
}
fn empty_job(id: &str) -> Candidate {
    let (brief, _) = exchange(id);
    candidate(Source::Agy, agy_rows(&brief, &json!({"findings":[]})))
}
#[test]
fn empty_sweeps_require_all_bound_jobs() {
    let data = blank();
    check(&data, |id| vec![empty_job(id)]).unwrap();
    assert_reason(check(&data, |_| vec![]), &Error::NoTranscript);
    for job in ["one", "two", "three"] {
        check_empty(&data, job);
    }
    assert_reason(check(&data, agy_candidate), &Error::UnexpectedFindings);
    let mut listed = data;
    listed["validators"] = json!(1);
    listed["validator_ids"] = json!(["v"]);
    assert!(check(&listed, agy_candidate).is_err());
}
#[test]
fn full_sweeps_require_nonce_and_null_deviation() {
    for (key, bad) in [
        ("run_nonce", json!("")),
        ("run_nonce", json!("z".repeat(32))),
        ("kind", json!("partial")),
        ("deviation", json!("unexpected")),
    ] {
        let mut data = blank();
        data[key] = bad;
        assert!(Record::parse(&data.to_string()).is_err(), "{key}");
    }
}
#[test]
fn reordered_manifest_cannot_shrink_or_duplicate_jobs() {
    let mut data = script();
    data["sweep_agent_ids"] = json!(["three", "two", "one"]);
    check(&data, agy_candidate).unwrap();
    for (key, from, to, reason) in [
        (
            "three",
            r#""sweep_index":2"#,
            r#""sweep_index":0"#,
            Error::RepeatedJob,
        ),
        (
            "one",
            r#""sweep_agents":3"#,
            r#""sweep_agents":5"#,
            Error::JobCount,
        ),
    ] {
        assert_reason(changed_manifest(&data, key, from, to), &reason);
    }
}
fn changed_manifest(data: &Value, key: &str, from: &str, to: &str) -> Result<Proof> {
    check(data, |id| {
        let mut rows = agy_candidate(id);
        if id == key {
            let (prompt, answer) = exchange(id);
            rows[0].text = Ok(agy_rows(&prompt.replace(from, to), &answer));
        }
        rows
    })
}

#[test]
fn omitted_validator_chunk_cannot_erase_sweep_evidence() {
    let mut data = script();
    let mut extra = data["items"][0].clone();
    extra["id"] = json!("G");
    extra["line"] = json!(9);
    data["items"].as_array_mut().unwrap().push(extra.clone());
    data["findings"] = json!(2);
    data["open_fix"] = json!(2);
    data["verdicts"]["CONFIRMED_NEW"] = json!(2);
    let store = |id: &str| {
        if id != "three" {
            return agy_candidate(id);
        }
        let (brief, _) = exchange("three");
        vec![candidate(
            Source::Agy,
            agy_rows(&brief, &json!({"findings":[extra]})),
        )]
    };
    assert_reason(check(&data, store), &Error::Unjudged);
    assert_reason(check(&script(), store), &Error::SweepMismatch);
}

#[test]
fn standalone_validator_matches_run_and_answer() {
    standalone("codex", Source::Codex);
    standalone("claude", Source::Claude);
}
fn standalone(runtime: &str, source: Source) {
    let mut data = script();
    data["runtime"] = json!(runtime);
    let verify = |from: &str, to: &str, time| validate(&data, source, from, to, time);
    verify("", "", 10).unwrap();
    for (from, to) in [
        ("worker", "wrong"),
        ("0123456789abcdef", "wrong"),
        ("yes", "wrong"),
        ("validator", "other"),
    ] {
        assert!(verify(from, to, 10).is_err(), "{runtime} {from}");
    }
    assert_reason(verify("", "", 9), &Error::Stale);
}
fn validate(data: &Value, source: Source, from: &str, to: &str, time: i64) -> Result<Proof> {
    check(data, |id| {
        let mut rows = providers::standalone(source, id);
        if id == "v" {
            rows[0].modified = time;
            rows[0].text = Ok(rows[0].text.as_ref().unwrap().replace(from, to));
        }
        rows
    })
}
fn check_empty(data: &Value, job: &str) {
    assert_reason(
        check(data, |id| {
            let mut c = empty_job(id);
            if id == job {
                c.modified = 9;
            }
            vec![c]
        }),
        &Error::Stale,
    );
    assert_reason(
        check(data, |id| {
            let mut c = empty_job(id);
            if id == job {
                c.text = c.text.map(|s| s.replace(r#"\"worker\""#, r#"\"wrong\""#));
            }
            vec![c]
        }),
        &Error::Binding("worker_session differs"),
    );
}
