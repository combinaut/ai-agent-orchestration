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
