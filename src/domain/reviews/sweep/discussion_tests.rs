use super::discussion::{claims, context};
use crate::domain::reviews::gate::evidence::MARKER;
use serde_json::{Value, json};

fn fixture() -> (Value, Value, Value, Value) {
    let record: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/record.json"
    ))
    .unwrap();
    let pr = json!({"user":{"login":"me"}});
    let comment = json!({"id":7,"user":{"login":"me"},"body":body(&record)});
    let review = json!({"state":"APPROVED","author_association":"OWNER","commit_id":record["head"],"body":"Sweep dispute 7/F: handled"});
    (record, pr, comment, review)
}
fn body(record: &Value) -> String {
    format!("{MARKER}\n<!-- orch-sweep-record\n{record}\n-->")
}
#[test]
fn disputes_require_trusted_publishers_and_approving_collaborators() {
    let (r, pr, comment, mut review) = fixture();
    let url = r["pr"].as_str().unwrap();
    let read =
        |c: &Value, v: &Value| claims(url, &pr, std::slice::from_ref(c), std::slice::from_ref(v));
    assert_eq!(read(&comment, &review)[&("a".into(), "s".into())], "7/F");
    assert!(
        claims(
            "other",
            &pr,
            std::slice::from_ref(&comment),
            std::slice::from_ref(&review)
        )
        .is_empty()
    );
    for (key, val) in [
        ("state", "COMMENTED"),
        ("author_association", "NONE"),
        ("commit_id", "other"),
        ("body", "Sweep dispute 8/F: correct"),
    ] {
        let mut invalid = review.clone();
        invalid[key] = json!(val);
        assert!(read(&comment, &invalid).is_empty());
    }
    review["body"] = json!("Verdict: APPROVE\nSweep dispute 7/F: correct");
    review["state"] = json!("COMMENTED");
    assert_eq!(read(&comment, &review).len(), 1);
    review["state"] = json!("CHANGES_REQUESTED");
    assert!(read(&comment, &review).is_empty());
}
#[test]
fn claims_require_trusted_undisputed_fixes() {
    let (r, pr, mut comment, review) = fixture();
    let url = r["pr"].as_str().unwrap();
    let read =
        |c: &Value, v: &Value| claims(url, &pr, std::slice::from_ref(c), std::slice::from_ref(v));
    comment["user"]["login"] = json!("other");
    assert!(read(&comment, &review).is_empty());
    comment["author_association"] = json!("MEMBER");
    assert_eq!(read(&comment, &review).len(), 1);
    for (key, value) in [("class", "nit"), ("dispute", "6/D")] {
        let mut changed = r.clone();
        changed["open_fix"] = json!(0);
        changed["items"][0][key] = json!(value);
        comment["body"] = json!(body(&changed));
        assert!(read(&comment, &review).is_empty());
    }
}

#[test]
fn context_keeps_recent_messages_and_summarizes_sweeps() {
    let (_, pr, comment, review) = fixture();
    let thread = json!({"user":{"login":"u"},"path":"p","line":7,"body":"text","state":"OPEN"});
    let mut comments = (0..51)
        .map(|n| json!({"body":format!("entry-{n}!") }))
        .collect::<Vec<_>>();
    comments.push(comment);
    let text = context(&pr, &comments, &[thread], &[review, json!({"body":""})]);
    assert!(text.contains("- me: a:1 bug fix CONFIRMED_NEW: s; reason: yes"));
    assert!(!text.contains("entry-0!"));
    assert!(text.contains("entry-1!"));
    assert!(text.contains("Review thread comment by u on p:7:\ntext"));
    assert!(text.contains("Review by  (APPROVED):\nSweep dispute"));
    assert_eq!(text.matches("Review by ").count(), 1);
    assert_eq!(text.matches("Comment by ").count(), 50);
}

#[test]
fn dispute_carries_only_the_matching_claim() {
    let (data, pr, c, mut review) = fixture();
    for state in ["APPROVED", "COMMENTED"] {
        review["state"] = json!(state);
        review["body"] = json!("Verdict: APPROVE\nSweep dispute 7/F: handled");
        let carried = claims(
            data["pr"].as_str().unwrap(),
            &pr,
            std::slice::from_ref(&c),
            std::slice::from_ref(&review),
        );
        assert_carry(data["items"][0].clone(), &carried);
    }
}
fn assert_carry(mut initial: Value, carried: &super::discussion::Claims) {
    use super::{jobs::Answer, report};
    initial["line"] = json!(42);
    let mut other = initial.clone();
    other["summary"] = json!("different");
    let findings = report::distinct(&[Answer {
        id: "s".into(),
        values: vec![initial, other],
    }]);
    let decisions = ["F1", "F2"]
        .map(|id| json!({"id":id,"verdict":"CONFIRMED_NEW","class":"fix","reason":"finding"}));
    let mut result = json!({});
    report::finish(
        &mut result,
        &[],
        &[Answer {
            id: "v".into(),
            values: decisions.into(),
        }],
        findings,
        carried,
    )
    .unwrap();
    assert_eq!(result["open_fix"], 1);
    assert_eq!(result["items"][0]["dispute"], "7/F");
    assert!(result["items"][1]["dispute"].is_null());
}
