use super::watch::*;
use serde_json::{Value, json};

fn ready() -> Value {
    json!({"title":"T","draft":false,"sha":"a","conflict":false,"ci":"SUCCESS","author":"me","requested":false})
}
fn update(was: &Value, mut patch: Value) -> Value {
    let mut now = was.clone();
    now.as_object_mut()
        .unwrap()
        .extend(std::mem::take(patch.as_object_mut().unwrap()));
    now
}
#[test]
fn events_distinguish_actionable_updates() {
    let a = ready();
    assert_eq!(
        event("u", &Value::Null, &mut ready()).unwrap(),
        "new: u — T by me (ready)"
    );
    assert_eq!(event("u", &a, &mut ready()), None);
    assert_eq!(event("u", &a, &mut update(&a, json!({"sha":""}))), None);
    for (patch, line) in [
        (json!({"draft":true}), "changed: u — T: back to draft"),
        (json!({"ci":"PENDING"}), "changed: u — T: CI running"),
        (json!({"ci":"FAILURE"}), "changed: u — T: CI failing"),
        (json!({"ci":null}), "changed: u — T: CI cleared"),
        (json!({"ci":"CUSTOM"}), "changed: u — T: CI CUSTOM"),
        (json!({"conflict":true}), "changed: u — T: now conflicts"),
        (
            json!({"requested":true}),
            "ready: u — T: review requested again",
        ),
        (
            json!({"sha":"bbbbbbbb"}),
            "ready: u — T: new commits (bbbbbbb)",
        ),
        (
            json!({"sha":"b","conflict":true}),
            "changed: u — T: new commits (b), now conflicts",
        ),
        (
            json!({"sha":"b","ci":"FAILURE"}),
            "changed: u — T: new commits (b), CI failing",
        ),
    ] {
        assert_eq!(event("u", &a, &mut update(&a, patch)).unwrap(), line);
    }
}
#[test]
fn readiness_recovers() {
    let a = ready();
    assert_eq!(
        event("u", &update(&a, json!({"ci":"PENDING"})), &mut ready()).unwrap(),
        "ready: u — T: CI green"
    );
    assert_eq!(
        event("u", &update(&a, json!({"conflict":true})), &mut ready()).unwrap(),
        "ready: u — T: conflicts cleared"
    );
    assert_eq!(
        event("u", &update(&a, json!({"conflict":null})), &mut ready()).unwrap(),
        "ready: u — T: merge state known"
    );
    for patch in [
        json!({"sha":""}),
        json!({"requested":true}),
        json!({"sha":null}),
    ] {
        let old = update(&a, patch);
        assert_eq!(event("u", &old, &mut ready()), None);
    }
}
#[test]
fn unknown_mergeability_defers_only_ready_changes() {
    let a = ready();
    let mut unknown = update(&a, json!({"conflict":null}));
    assert_eq!(event("u", &a, &mut unknown), None);
    assert_eq!(unknown["last_conflict"], false);
    assert!(unknown["pending_ready"].is_null());
    let mut new = update(&unknown, json!({"sha":"b"}));
    event("u", &unknown, &mut new);
    assert_eq!(new["pending_ready"], true);
    let mut next = update(&a, json!({"sha":"b","conflict":null}));
    event("u", &new, &mut next);
    assert_eq!(next["pending_ready"], true);
    assert_eq!(next["last_conflict"], false);
    let mut failed = update(&a, json!({"ci":"ERROR","conflict":null}));
    event("u", &next, &mut failed);
    assert!(failed["pending_ready"].is_null());
    let mut conflict = update(&a, json!({"conflict":true}));
    assert_eq!(
        event("u", &next, &mut conflict).unwrap(),
        "changed: u — T: new commits (a), now conflicts"
    );
    let mut draft = update(&a, json!({"draft":true,"ci":null}));
    assert!(
        event("u", &next, &mut draft)
            .unwrap()
            .starts_with("changed:")
    );
}
#[test]
fn departures_preserve_personal_team_and_tracked_reviews() {
    let after = json!({"a":ready(),"b":{"draft":true},"e":ready()});
    assert_eq!(counts(&after), "now: 2 actionable, 3 total");
    let before = json!({"a":{},"c":{},"d":{"misses":2}});
    assert_eq!(
        missing(&before, &after)
            .iter()
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>(),
        ["d", "c"]
    );
    let empty = json!({});
    for (state, expected) in [
        ("OPEN", "cleared"),
        ("CLOSED", "closed"),
        ("MERGED", "merged"),
    ] {
        assert_eq!(
            departure(&json!({"state":state}), "me", &empty),
            Some(expected)
        );
    }
    for reviewer in [json!({"login":"ME"}), json!({"slug":"team"})] {
        let pr =
            json!({"state":"OPEN","reviewRequests":{"nodes":[{"requestedReviewer":reviewer}]}});
        assert_eq!(departure(&pr, "me", &empty), Some("requested"));
    }
    let pr = json!({"state":"OPEN","url":"u","headRefOid":"sha"});
    assert_eq!(departure(&pr, "me", &json!({"u":{"sha":"other"}})), None);
}
