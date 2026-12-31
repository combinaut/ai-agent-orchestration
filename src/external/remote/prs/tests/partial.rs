use super::*;
use crate::{
    external::{remote::pages::prs::fragment, watch::Store},
    watchers::{Mode, State},
};
#[test]
fn unreadable_pr_excludes_only_that_key() {
    let (_root, paths) = setup_home();
    let row = json!({"title":"Ship","head":"a".repeat(40),"base":"main","lines":{}});
    let file = paths.orch.state("watchers").join("pulls.json");
    for (bad, errors) in [
        (row.clone(), json!(["pr:a/b#2"])),
        (row.clone(), json!(["settings:a/b#2"])),
        (row.clone(), json!(["settings:a/b#2", "pr:a/b#2"])),
        (json!(null), json!([])),
        (
            json!({"title":"Bad","base":"","head":"a".repeat(40),"lines":{}}),
            json!([]),
        ),
        (
            json!({"title":"Bad","base":"main","head":"x","lines":{}}),
            json!([]),
        ),
    ] {
        write_pulls(
            &paths,
            &json!({"before":{"prs":{"a/b#1":row,"a/b#2":bad},"unreadable":errors}}),
        );
        let list = pulls(&file, 1, false).unwrap();
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].number, 1);
        assert!(fragment(&list).contains("1 unreadable"));
    }
}

#[test]
fn failed_search_is_not_an_empty_list() {
    let (_root, paths) = setup_home();
    write_pulls(
        &paths,
        &json!({"before":{"prs":{},"unreadable":["github:0"]}}),
    );
    assert!(pulls(&paths.orch.state("watchers").join("pulls.json"), 1, false).is_none());
}

#[test]
fn heartbeat_allows_a_tick_during_collection_only() {
    let (_root, paths) = setup_home();
    write_pulls(&paths, &json!({"before":{"prs":{}}}));
    let t = heartbeat(&paths.orch.state("watchers").join("pulls.heartbeat")).unwrap();
    for (delta, stale) in [(3600, true), (1, false)] {
        assert_eq!(
            Readings::default()
                .collect(&paths, &Values::default(), t - delta)
                .is_stale(),
            stale
        );
    }
}

#[test]
fn unreadable_pr_absent_from_file_is_counted() {
    let (_root, paths) = setup_home();
    write_pulls(
        &paths,
        &json!({"before":{"prs":{},"unreadable":["pr:a/b#1"]}}),
    );
    let list = pulls(&paths.orch.state("watchers").join("pulls.json"), 1, false).unwrap();
    assert_eq!(list.unreadable, 1);
    assert_eq!(list.items, []);
}

#[test]
fn list_entry_limit_refuses_an_oversized_input() {
    let (_root, paths) = setup_home();
    let rows: BTreeMap<_, _> = (0..4097)
        .map(|n| (format!("a/b#{n}"), json!(null)))
        .collect();
    write_pulls(&paths, &json!({"before":{"prs":rows}}));
    assert!(pulls(&paths.orch.state("watchers").join("pulls.json"), 1, false).is_none());
}

#[test]
fn failed_pass_keeps_the_scan_time_and_withholds_approval_until_recovery() {
    let (root, paths) = setup_home();
    let dir = paths.orch.state("watchers");
    let mut db = Store::open(&dir).unwrap();
    let head = "a".repeat(40);
    write_gate(root.path(), "example/shop", 2, &head, "other", true);
    let mut readings = Readings::default();
    let now = crate::external::remote::clock::since_1970() + 30;
    let mut poll = || readings.collect(&paths, &Values::default(), now);
    let checkpoint = |t: i64| State {
        before: json!({"captured_utc":t,"prs":{"example/shop#2":{"title":"Ship","head":head,"base":"main","lines":{"APPROVED":"yes"}}}}),
        ..State::default()
    };
    db.save(Mode::Pulls, checkpoint(1000), &[], 1000).unwrap();
    let live = poll();
    assert_eq!(live.captured_utc, 1000);
    assert!(live.items[0].gate.review);
    for n in 1..=3 {
        db.outcome(Mode::Pulls, false, 1000 + n).unwrap();
        let stale = poll();
        assert_eq!(stale.status, PrsStatus::Stale { last_ok_utc: 1000 });
        assert_eq!(stale.items[0].number, 2);
        let html = fragment(&stale);
        assert!(!html.contains('✓') && !html.contains("class=\"g\""));
    }
    db.save(Mode::Pulls, checkpoint(1100), &[], 1100).unwrap();
    let recovered = poll();
    assert_eq!(recovered.status, PrsStatus::Live);
    assert_eq!(recovered.captured_utc, 1100);
    assert!(recovered.items[0].gate.review);
}

#[test]
fn missing_owners_keeps_current_rows_without_green_approvals() {
    let (_root, paths) = setup_home();
    let row =
        json!({"title":"Ship","head":"a".repeat(40),"base":"main","lines":{"APPROVED":"yes"}});
    write_pulls(
        &paths,
        &json!({"before":{"prs":{"a/b#1":row,"a/b#2":row},"unreadable":["owners"]}}),
    );
    let now = heartbeat(&paths.orch.state("watchers").join("pulls.heartbeat")).unwrap();
    let snap = Readings::default().collect(&paths, &Values::default(), now);
    assert_eq!(snap.total_count(), 2);
    let html = fragment(&snap);
    assert!(html.contains("Watcher owners unavailable"));
    assert!(!html.contains("class=\"g\""));
}

#[test]
fn cold_failed_pass_requires_a_previous_scan_time() {
    let (_root, paths) = setup_home();
    let mut body = json!({"fails":1,"before":{"prs":{"a/b#1":{"title":"Ship","head":"a".repeat(40),"base":"main","lines":{"APPROVED":"yes"}}}}});
    let read = |data: &serde_json::Value| {
        write_pulls(&paths, data);
        let now = heartbeat(&paths.orch.state("watchers").join("pulls.heartbeat")).unwrap();
        Readings::default().collect(&paths, &Values::default(), now)
    };
    assert!(matches!(read(&body).status, PrsStatus::Unavailable { .. }));
    body["before"]["captured_utc"] = 1000.into();
    let stale = read(&body);
    assert_eq!(stale.status, PrsStatus::Stale { last_ok_utc: 1000 });
    assert_eq!(stale.items[0].number, 1);
    assert!(!fragment(&stale).contains("class=\"g\""));
}
