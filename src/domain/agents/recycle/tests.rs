use super::{Decision::*, usage::Stage, *};
use serde_json::json;
fn policy() -> Policy {
    Policy {
        soft: 300_000.into(),
        hard: 450_000.into(),
        timeout: 600.,
        percentage: 55.into(),
    }
}

fn check(input: &Value, expected: Decision) {
    assert_eq!(decide(&policy(), input, &Value::Null), expected, "{input}");
}
#[test]
fn priority() {
    check(
        &json!({"value":{"tokens":450_000},"slot":true,"answer":"NOW"}),
        WaitSlot,
    );
    check(&json!({"value":{"tokens":450_000}}), Boundary);
    check(&json!({"slot":true,"hard_pending":true}), WaitSlot);
    check(&json!({"hard_pending":true}), Boundary);
    check(
        &json!({"value":{"tokens":120_000,"window":200_000}}),
        Boundary,
    );
    check(
        &json!({"value":{"remaining":55,"window":1_000_000}}),
        Boundary,
    );
}

#[test]
fn silence() {
    check(&json!({"elapsed":600}), Reask);
    check(&json!({"elapsed":600,"idle":true}), Ask);
    check(&json!({"elapsed":300}), WaitReply);
    check(&json!({"pending":true}), WaitReply);
    check(&json!({}), Ask);
}

#[test]
fn finish() {
    for (tokens, text, decision) in [
        (310_000, "FINISH 100000 type check", WaitDone),
        (310_000, "FINISH 150000 type check", CleanPoint),
        (300_000, "FINISH 10 checks", WaitDone),
        (300_000, "FINISH ten fix", Invalid),
        (300_000, "FINISH 100k checks", WaitDone),
        (300_000, "FINISH 150000 checks", CleanPoint),
        (420_000, "FINISH 30000 checks", CleanPoint),
        (420_000, "FINISH 100000 checks", CleanPoint),
        (300_000, "FINISH 1", Invalid),
    ] {
        check(
            &json!({"value":{"tokens":tokens,"window":1_000_000},"answer":text}),
            decision,
        );
    }
    for answer in ["NOW", "now", "NOW.", "nOw."] {
        check(&json!({"answer":answer}), Handoff);
    }
}
#[test]
fn unknown_consumption() {
    for v in [
        json!({}),
        json!({"tokens":null,"window":1_000_000}),
        json!({"remaining":40}),
    ] {
        check(
            &json!({"value":v,"answer":"FINISH 150000 checks"}),
            CleanPoint,
        );
        check(
            &json!({"value":v,"answer":"FINISH 100000 checks"}),
            WaitDone,
        );
    }
}

#[test]
fn percent() {
    let v = json!({"remaining":66.7,"window":1_000_000});
    check(
        &json!({"value":v,"answer":"FINISH 117000 checks"}),
        CleanPoint,
    );
    check(
        &json!({"value":v,"answer":"FINISH 116999 checks"}),
        WaitDone,
    );
    for v in [
        json!({"remaining":69,"window":1_000_000}),
        json!({"remaining":45}),
    ] {
        assert_eq!(
            Usage::new(&policy(), &v, &Value::Null).stage(&policy()),
            Some(Stage::Soft)
        );
    }
}
#[test]
fn thresholds() {
    for value in [
        json!({"tokens":120_000,"window":200_000}),
        json!({"remaining":55,"window":1_000_000}),
    ] {
        check(&json!({"value":value}), Boundary);
    }
    let equal = Policy {
        hard: 300_000.into(),
        ..policy()
    };
    assert_eq!(
        decide(
            &equal,
            &json!({"value":{"tokens":300_000,"window":1_000_000}}),
            &Value::Null
        ),
        Boundary
    );
    let low = Policy {
        hard: 100_000.into(),
        ..policy()
    };
    assert_eq!(
        decide(&low, &json!({"value":{"tokens":180_000}}), &Value::Null),
        Ask
    );
}

#[test]
fn cached_window() {
    let mut input = json!({"value":{"tokens":180_000,"model":"gpt-6.1-sol"}});
    let row = json!({"slug":"gpt-6.1-sol","context_window":200_000});
    let cache = json!({"models":[row]});
    assert_eq!(decide(&policy(), &input, &cache), Boundary);
    for rows in [
        json!(null),
        json!({}),
        json!([null, row]),
        json!([row, null]),
        json!([{"slug":42,"context_window":200_000}]),
    ] {
        assert_eq!(decide(&policy(), &input, &json!({"models":rows})), Ask);
    }
    input["value"]["window"] = "1000000".into();
    assert_eq!(decide(&policy(), &input, &cache), Ask);
}

#[test]
fn malformed() {
    for size in [
        json!(true),
        json!(false),
        json!(200_000.5),
        json!(null),
        json!("bad"),
        json!(0),
        json!(-1),
    ] {
        let v = json!({"tokens":180_000,"model":"gpt-x","window":size});
        let cache = json!({"models":[{"slug":"gpt-x","context_window":size}]});
        assert_eq!(decide(&policy(), &json!({"value":v}), &cache), Ask);
    }
}

#[test]
fn decimal_boundaries() {
    let input: Value =
        serde_json::from_str(r#"{"value":{"remaining":55.000000000000001,"window":1000000}}"#)
            .unwrap();
    check(&input, Ask);
    for (remaining, decision) in [
        ("66.700000000000001", WaitDone),
        ("66.7", CleanPoint),
        ("66.699999999999999", CleanPoint),
    ] {
        check(
            &json!({"value":{"remaining":remaining,"window":1_000_000},"answer":"FINISH 117k tests"}),
            decision,
        );
    }
}

#[test]
fn wide_projection() {
    let policy = Policy {
        hard: 9_000_000_000_u64.into(),
        ..policy()
    };
    let mut input = json!({"value":{"window":"20000000000","tokens":4_000_000_000_u64},"answer":"FINISH 5000000k tests"});
    assert_eq!(decide(&policy, &input, &Value::Null), CleanPoint);
    input["answer"] = "FINISH 4999999k tests".into();
    assert_eq!(decide(&policy, &input, &Value::Null), WaitDone);
}
