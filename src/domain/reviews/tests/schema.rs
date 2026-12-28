use super::*;
fn refusal(path: &str, bad: &Value) -> Option<Error> {
    Some(match path {
        "/head" | "/base" => Error::Sha(path[1..].into(), bad.as_str().unwrap().into()),
        "/mode" => Error::Mode,
        "/kind" => Error::Kind,
        "/deviation" => Error::Deviation,
        "/run_nonce" => Error::Nonce,
        "/model" => Error::Model,
        "/pr" => Error::Pr,
        "/pr_text" => Error::PrText,
        "/slices" | "/plan" => Error::PlanCount,
        "/sweep_agents" | "/sweep_agent_ids" => Error::Agents,
        "/validators" | "/validator_ids" | "/validator_ids/0" => Error::Validators,
        "/findings" => Error::Count,
        "/tree/head" | "/tree/status" | "/tree/untracked" => Error::DirtyTree,
        "/plan/0/files" | "/plan/0/lines" => Error::LineTotal,
        "/plan/0/name" => Error::Binary,
        "/plan/0" => Error::Oversized,
        "/verdicts/CONFIRMED_NEW" => Error::TooMany("ConfirmedNew".into(), 2, 1),
        "/items" => Error::FindingCount(1, 0, 0),
        "/items/0/id" | "/items/0/file" => Error::EmptyFinding,
        "/items/0/verdict" => Error::Group("F".into()),
        "/open_fix" => Error::OpenFix(0, 1),
        _ => return None,
    })
}

fn assert_field(path: &str, bad: &Value) {
    let mut data = script();
    *data.pointer_mut(path).unwrap() = bad.clone();
    let result = Record::parse(&data.to_string());
    if let Some(reason) = refusal(path, bad) {
        assert_reason(result, &reason);
        return;
    }
    let Some(Error::Schema(field, detail)) = result.err() else {
        panic!("missing schema refusal at {path}")
    };
    assert!(
        field.starts_with(path.split('/').nth(1).unwrap()),
        "{path}: {field} {detail}"
    );
}

#[test]
fn schema_refusals() {
    let cases: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/refusals.json"
    ))
    .unwrap();
    Record::parse(FIXTURE).unwrap();
    assert_field("/run_nonce", &json!("z".repeat(32)));
    for (path, bad) in cases.as_object().unwrap() {
        assert_field(path, bad);
    }
    for key in script()
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| *k != "tool")
    {
        let mut data = script();
        data.as_object_mut().unwrap().remove(key);
        match Record::parse(&data.to_string()).err() {
            Some(Error::MissingField(field)) => assert_eq!(&field, key),
            Some(Error::Schema(_, detail)) => assert_eq!(detail, format!("missing field `{key}`")),
            other => panic!("missing {key}: {other:?}"),
        }
    }
    assert!(matches!(Record::parse("{"), Err(Error::Json(_))));
    for bad in ["[]", "null"] {
        assert_reason(Record::parse(bad), &Error::Object);
    }
}

#[test]
fn plan_and_disputes() {
    let mut data = script();
    data["items"][0]["dispute"] = json!("25/F");
    data["open_fix"] = json!(0);
    for (slice, reason) in [
        (
            json!({"lines":401,"files":[{"path":"a","lines":401}]}),
            None,
        ),
        (
            json!({"lines":0,"name":"binary","files":[{"path":"b"}]}),
            None,
        ),
        (
            json!({"lines":0,"files":[{"path":"b","lines":null}]}),
            Some(Error::Binary),
        ),
        (
            json!({"lines":2,"files":[{"path":"a","lines":1},{"path":"a","lines":1}]}),
            Some(Error::DuplicatePath("a".into())),
        ),
    ] {
        data["plan"][0] = slice;
        let result = Record::parse(&data.to_string());
        if let Some(error) = reason {
            assert_reason(result, &error);
        } else {
            result.unwrap();
        }
    }
    let mut data = script();
    data["items"][0]["dispute"] = json!("a/F");
    assert_reason(Record::parse(&data.to_string()), &Error::Dispute);
}

#[test]
fn manifest_counts() {
    for (patch, reason) in [
        (json!({"clean":false}), Error::DirtyTree),
        (
            json!({"sweep_agents":2,"sweep_agent_ids":["one","two"]}),
            Error::Agents,
        ),
        (
            json!({"verdicts":{"CONFIRMED_REGRESSED":1}}),
            Error::TooFew("F".into(), "ConfirmedNew".into(), 1, 0),
        ),
        (
            json!({"plan":[{"lines":1,"files":[{"path":"a","lines":1}]},{"lines":1,"files":[{"path":"b","lines":1}]}]}),
            Error::PlanCount,
        ),
    ] {
        let mut data = script();
        data.as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        assert_reason(Record::parse(&data.to_string()), &reason);
    }
}

#[test]
fn findings_require_complete_identity_and_dispute_reference() {
    for field in ["category", "summary"] {
        let mut data = script();
        data["items"][0][field] = json!("");
        assert_reason(Record::parse(&data.to_string()), &Error::EmptyFinding);
    }
    for reference in ["5/", "/F", "1/a:b", "2/x\ny"] {
        let mut data = script();
        data["items"][0]["dispute"] = json!(reference);
        data["open_fix"] = json!(0);
        assert_reason(Record::parse(&data.to_string()), &Error::Dispute);
    }
}

#[test]
fn kept_nits_and_dropped_fixes_do_not_count_as_open() {
    let mut data = script();
    let mut removed = data["items"][0].clone();
    removed["id"] = json!("D");
    removed["verdict"] = json!("FALSE");
    data["dropped"] = json!([removed]);
    data["findings"] = json!(2);
    data["verdicts"]["FALSE"] = json!(1);
    data["items"][0]["class"] = json!("nit");
    data["open_fix"] = json!(0);
    Record::parse(&data.to_string()).unwrap();
    data["dropped"][0]["id"] = json!("F");
    assert_reason(
        Record::parse(&data.to_string()),
        &Error::DuplicateFinding("F".into()),
    );
}
