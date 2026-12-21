use super::{display, queue::Queue, select};
use jiff::Timestamp;
use serde_json::{Value, json};

#[test]
fn ready_request_matches_list_and_dispatch_queue() {
    let input = include_str!("../../../../tests/fixtures/reviews/requests.json");
    let expected = include_str!("../../../../tests/fixtures/reviews/queue.json");
    let markdown = include_str!("../../../../tests/fixtures/reviews/list.md");
    let now = Timestamp::UNIX_EPOCH;
    let ledger = json!({});
    let requests = serde_json::from_str(input).unwrap();
    let entries = select(requests, vec![], &ledger, "reviewer");
    assert_eq!(
        display::render(&entries, "all repos", false, now),
        markdown.trim_end()
    );
    let mut queue = Queue::default();
    queue.add(&entries[0], &ledger, "reviewer", "test", now);
    queue.entries[0]["cwd"] = Value::Null;
    let actual = json!({
        "scope":"all repos", "model":"test", "queue":queue.entries,
        "blocked":queue.blocked, "stuck":queue.stuck, "skipped":queue.skipped
    });
    assert_eq!(actual, serde_json::from_str::<Value>(expected).unwrap());
}

#[test]
fn selection_excludes_duplicates_automation_and_own_prs() {
    let entry = |title: &str, name: &str, number: u64| json!({"url":number.to_string(),"number":number,"title":title,"author":{"login":name}});
    let live = entry("live", "someone", 1);
    let ignored = entry("ignored", "someone", 7);
    let mut tracked = entry("old", "someone", 6);
    tracked["myReviews"] = json!({"nodes":[{"commit":{"oid":"abc"}}]});
    let requests = vec![
        live.clone(),
        live.clone(),
        entry("Automatic Update of README now", "bot", 2),
        entry("Changes by create-pull-request v2", "bot", 3),
        entry("mine", "ME", 4),
    ];
    let selected = select(requests, vec![ignored, tracked.clone()], &json!({}), "me");
    assert_eq!(selected, [tracked, live]);
}

#[test]
fn tracking_uses_current_state_then_review_history() {
    let mut pr = json!({"headRefOid":"a","url":"u"});
    assert!(!super::tracked(&pr, &json!({})));
    let ledger = json!({"u":{"sha":"b"}});
    assert!(super::tracked(&pr, &ledger));
    pr["headRefOid"] = json!("");
    assert!(!super::tracked(&pr, &ledger));
    pr["headRefOid"] = json!("a");
    pr["myReviews"] = json!({"nodes":[{"commit":{"oid":"a"}}]});
    assert!(!super::tracked(&pr, &json!({})));
    pr["headRefOid"] = json!("b");
    assert!(super::tracked(&pr, &json!({})));
    assert!(!super::tracked(&pr, &ledger));
    for state in ["blocked", "retry", "pending"] {
        let ledger = json!({"u":{"heads":{"b":{"state":state}}}});
        assert!(super::tracked(&pr, &ledger));
    }
}

#[test]
fn snapshot_and_buckets_capture_live_status() {
    use super::Bucket::*;
    let check = |pr: &Value, bucket, label: &str| {
        assert_eq!(super::bucket(pr), bucket);
        assert!(
            display::render(
                std::slice::from_ref(pr),
                "all",
                false,
                Timestamp::UNIX_EPOCH
            )
            .contains(label)
        );
    };
    let mut pr = json!({"url":"u","title":"T","headRefOid":"a","isDraft":false,"author":{"login":"a","__typename":"Bot"},"reviewRequests":{"nodes":[{"requestedReviewer":{"login":"ME"}}]},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"PENDING"}}}]}});
    assert_eq!(
        super::snapshot(std::slice::from_ref(&pr), "me"),
        json!({"u":{"title":"T","sha":"a","draft":false,"author":"a (bot)","requested":true,"ci":"PENDING","conflict":false}})
    );
    check(&pr, Running, "CI running");
    pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"] = json!("ERROR");
    check(&pr, Failed, "CI failing |");
    pr["mergeable"] = json!("CONFLICTING");
    check(&pr, Conflict, "conflicts |");
    assert_eq!(
        super::snapshot(std::slice::from_ref(&pr), "me")["u"]["conflict"],
        true
    );
    pr["mergeable"] = json!("UNKNOWN");
    check(&pr, Unknown, "merge state unknown |");
    assert!(super::snapshot(std::slice::from_ref(&pr), "me")["u"]["conflict"].is_null());
    pr["isDraft"] = json!(true);
    assert_eq!(super::bucket(&pr), Draft);
}
#[test]
fn author_labels() {
    assert_eq!(super::author(&json!({})), "unknown");
    assert_eq!(
        super::author(&json!({"author":{"login":"Copilot"}})),
        "Copilot (bot)"
    );
}

#[test]
fn pending_and_blocked_heads_are_reported_without_dispatch() {
    let mut q = Queue::default();
    let mut pr = json!({"url":"u","headRefOid":"a"});
    let mut ledger = json!({"u":{"heads":{"a":{"state":"pending","at":"1970-01-01T00:01:00Z"}}}});
    let now = Timestamp::from_second(1860).unwrap();
    q.add(
        &pr,
        &ledger,
        "me",
        "model",
        Timestamp::from_second(1859).unwrap(),
    );
    assert_eq!(q.stuck, Vec::<Value>::new());
    q.add(&pr, &ledger, "me", "model", now);
    assert_eq!(q.stuck[0]["minutes"], 30);
    ledger["u"]["heads"]["a"]["state"] = json!("blocked");
    q.add(&pr, &ledger, "me", "model", now);
    assert_eq!(q.blocked.len(), 1);
    assert_eq!(q.stuck.len(), 1);
    assert_eq!(q.skipped, 3);
    assert_eq!(q.entries, Vec::<Value>::new());
    ledger["u"]["heads"]["a"]["state"] = json!("retry");
    q.add(&pr, &ledger, "me", "model", now);
    assert_eq!(q.entries[0]["kind"], "re-review");
    pr["isDraft"] = json!(true);
    q.add(&pr, &ledger, "me", "model", now);
    assert_eq!(q.entries.len(), 1);
}

#[test]
fn repeated_request_needs_a_later_personal_event() {
    let mut pr = json!({"url":"u","headRefOid":"a","reviewRequests":{"nodes":[{"requestedReviewer":{"login":"me"}}]},"timelineItems":{"nodes":[{"requestedReviewer":{"login":"me"},"createdAt":"1970-01-01T00:00:00Z"}]}});
    let ledger = json!({"u":{"heads":{"a":{"state":"done","at":"1970-01-01T00:00:00Z"}}}});
    let mut queue = Queue::default();
    queue.add(&pr, &ledger, "me", "model", Timestamp::UNIX_EPOCH);
    assert_eq!(queue.skipped, 1);
    pr["timelineItems"]["nodes"][0]["createdAt"] = json!("1970-01-01T00:00:01Z");
    queue.add(&pr, &ledger, "me", "model", Timestamp::UNIX_EPOCH);
    assert_eq!(queue.entries[0]["kind"], "re-request");
    assert_eq!(
        queue.entries[0]["agent"],
        super::queue::agent("", 0, "a", "1970-01-01T00:00:00Z")
    );
    assert_ne!(
        queue.entries[0]["agent"],
        super::queue::agent("", 0, "a", "")
    );
}

#[test]
fn actionable_view_keeps_ready_rows_and_hides_drafts() {
    let entries = [
        json!({"title":"visible"}),
        json!({"title":"hidden","isDraft":true}),
    ];
    let text = display::render(&entries, "all", true, Timestamp::UNIX_EPOCH);
    assert!(text.contains("visible"));
    assert!(!text.contains("hidden"));
}

#[test]
fn completed_retake_discards_previous_state() {
    use super::ledger::{Change, change};
    let mut ledger = json!({"u":{"sha":"a"}});
    assert!(change(
        &mut ledger,
        "u",
        "a",
        json!({}),
        &Change::Claim(true)
    ));
    let done = json!({"state":"done","at":"now"});
    assert!(change(&mut ledger, "u", "a", done.clone(), &Change::Mark));
    assert_eq!(ledger["u"]["heads"]["a"], done);
}
