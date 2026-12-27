use super::*;
use jiff::Timestamp;
fn pr() -> Value {
    json!({"url":"u","title":"t","repository":{"nameWithOwner":"org/app"},"number":1,"headRefOid":"abcdefg","isDraft":false,"mergeable":"MERGEABLE","state":"OPEN"})
}
fn queue(p: &Value, data: &Value) -> Vec<Value> {
    let mut q = queue::Queue::default();
    q.add(p, data, "me", "worker", Timestamp::UNIX_EPOCH);
    q.entries
}
#[test]
fn identity_and_merge_state() {
    let mut p = pr();
    let name = queue(&p, &Value::Null)[0]["agent"].clone();
    p["repository"]["nameWithOwner"] = json!("org/other");
    assert_ne!(name, queue(&p, &Value::Null)[0]["agent"]);
    p = pr();
    p["headRefOid"] = json!("changed");
    assert_ne!(name, queue(&p, &Value::Null)[0]["agent"]);
    p["mergeable"] = json!("UNKNOWN");
    assert_eq!(queue(&p, &Value::Null), Vec::<Value>::new());
}

#[test]
fn moved_heads_queue_once_even_after_manual_review() {
    let mut p = pr();
    let old = json!({"u":{"heads":{"old":{"state":"done"}}}});
    for sha in ["old", "abcdefg", ""] {
        p["myReviews"] = json!({"nodes":[{"commit":{"oid":sha}}]});
        let selected = select(vec![], vec![p.clone()], &old, "me");
        assert_eq!(selected, [p.clone()]);
        assert_eq!(queue(&p, &old)[0]["kind"], "re-review");
        assert_eq!(
            select(vec![], vec![p.clone()], &Value::Null, "me").len(),
            usize::from(sha == "old")
        );
    }
    let done = json!({"u":{"heads":{"old":{"state":"done"},"abcdefg":{"state":"done"}}}});
    p["body"] = json!("edited");
    assert_eq!(
        select(vec![], vec![p.clone()], &done, "me"),
        Vec::<Value>::new()
    );
    assert_eq!(queue(&p, &done), Vec::<Value>::new());
    for state in ["pending", "blocked"] {
        let data = json!({"u":{"heads":{"abcdefg":{"state":state},"later":{"state":"done"}}}});
        assert_eq!(queue(&p, &data), Vec::<Value>::new());
    }
}
#[test]
fn personal_requests_and_retry_visibility() {
    let mut p = pr();
    let retry = json!({"u":{"heads":{"abcdefg":{"state":"retry"}}}});
    assert_eq!(select(vec![], vec![p.clone()], &retry, "me"), [p.clone()]);
    assert_eq!(watch::departure(&p, "me", &retry), None);
    assert_eq!(queue(&p, &retry)[0]["kind"], "re-review");
    let mut done = json!({"u":{"heads":{"abcdefg":{"state":"done","at":"2026-01-01T00:00:00Z"}}}});
    p["timelineItems"] =
        json!({"nodes":[{"requestedReviewer":{"login":"me"},"createdAt":"2026-01-02T00:00:00Z"}]});
    p["reviewRequests"] = json!({"nodes":[{"requestedReviewer":{"slug":"team"}}]});
    assert_eq!(queue(&p, &done), Vec::<Value>::new());
    for who in ["copilot", "teammate", "me"] {
        p["reviewRequests"] = json!({"nodes":[{"requestedReviewer":{"login":who}}]});
        assert_eq!(snapshot(&[p.clone()], "me")["u"]["requested"], who == "me");
        assert_eq!(queue(&p, &done).len(), usize::from(who == "me"));
    }
    done["u"]["heads"]["abcdefg"]["at"] = json!("2026-01-03T00:00:00Z");
    assert_eq!(queue(&p, &done), Vec::<Value>::new());
}
#[test]
fn viewer_and_blocker_labels() {
    let query = include_str!("../../../external/reviews/list/search.graphql");
    assert!(
        query.contains("author: $me")
            && query.contains("reviewThreads(first: 100)")
            && query.contains("hasNextPage")
    );
    let mut p = pr();
    p["myReviews"] = json!({"nodes":[{"commit":{"oid":"old"}}]});
    assert_eq!(previous(&p), "old");
    p["reviewThreads"] = json!({"nodes":[{"isResolved":false}],"pageInfo":{"hasNextPage":true}});
    assert!(
        display::render(&[p], "scope", false, Timestamp::UNIX_EPOCH)
            .contains("1+ threads (first 100 checked)")
    );
    for (changes, label) in [
        (json!({}), "ready"),
        (json!({"conflict":true}), "conflicting"),
        (json!({"conflict":null}), "merge state unknown"),
        (json!({"ci":"FAILURE"}), "CI failing"),
        (json!({"ci":"PENDING"}), "waiting on CI"),
        (json!({"draft":true}), "draft"),
    ] {
        let mut row = snapshot(&[pr()], "me")["u"].clone();
        row.as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        assert!(
            watch::event("u", &Value::Null, &mut row)
                .unwrap()
                .ends_with(&format!("({label})"))
        );
    }
}
#[test]
fn simultaneous_changes_and_deferred_green() {
    let mut row = snapshot(&[pr()], "me")["u"].clone();
    row["ci"] = json!("SUCCESS");
    let mut next = row.clone();
    next["requested"] = json!(true);
    next["sha"] = json!("B");
    assert_eq!(
        watch::event("u", &row, &mut next).unwrap(),
        "ready: u — t: new commits (B), review requested again"
    );
    next = row.clone();
    next["requested"] = json!(true);
    next["ci"] = json!("FAILURE");
    assert_eq!(
        watch::event("u", &row, &mut next).unwrap(),
        "changed: u — t: review requested again, CI failing"
    );
    let mut unknown = row.clone();
    unknown["conflict"] = Value::Null;
    next["ci"] = json!("PENDING");
    assert!(
        watch::event("u", &next, &mut unknown)
            .unwrap()
            .contains("CI green")
    );
    assert!(
        watch::event("u", &unknown, &mut row)
            .unwrap()
            .starts_with("ready:")
    );
}
