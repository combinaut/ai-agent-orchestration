use super::*;
use serde_json::json;
pub(super) fn fixture(mode: Mode) -> Snapshot {
    let pr = json!({"id":"pr","url":"url","title":"Title","number":7,"repository":{"nameWithOwner":"a/b"},"state":"OPEN","headRefOid":"a","reviewThreads":{"pageInfo":{"hasNextPage":false},"nodes":[{"id":"a","isResolved":false},{"id":"b","isResolved":false}]},"latestReviews":{"pageInfo":{"hasNextPage":false},"nodes":[]},"latestOpinionatedReviews":{"pageInfo":{"hasNextPage":false},"nodes":[]},"reviews":{"nodes":[]},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS","contexts":{"pageInfo":{"hasNextPage":false},"nodes":[]}}}}]}});
    Snapshot {
        mode,
        scope: Scope {
            queries: vec![],
            owners: BTreeMap::new(),
            owner_error: None,
            clones: vec![],
        },
        rows: BTreeMap::from([("pr".into(), pr)]),
        bot: "bot".into(),
        local: BTreeMap::new(),
    }
}
#[test]
fn resolution_is_silent_and_replacement_realerts() {
    let mut snap = fixture(Mode::Pulls);
    let (first, _) = step(&State::default(), &snap, 0).unwrap();
    let row = snap.rows.get_mut("pr").unwrap();
    row["title"] = "Edited".into();
    row["reviewThreads"]["nodes"][0]["isResolved"] = true.into();
    let (second, e) = step(&first, &snap, 1).unwrap();
    assert_eq!(e, Vec::new());
    snap.rows.get_mut("pr").unwrap()["reviewThreads"]["nodes"][1]["id"] = "new".into();
    let (_, e) = step(&second, &snap, 2).unwrap();
    assert_eq!(e[0].text, "THREADS a/b#7 cleared");
    assert_eq!(e[1].text, "THREADS a/b#7 owner=? Edited [1 unresolved]");
}
#[test]
fn fresh_review_id_realerts_on_same_head() {
    let mut snap = fixture(Mode::Prs);
    snap.rows.get_mut("pr").unwrap()["latestReviews"]["nodes"] =
        json!([{"id":"r","state":"CHANGES_REQUESTED"}]);
    let (first, _) = step(&State::default(), &snap, 0).unwrap();
    snap.rows.get_mut("pr").unwrap()["latestReviews"]["nodes"][0]["id"] = "next".into();
    let (_, e) = step(&first, &snap, 1).unwrap();
    assert_eq!(e[0].text, "Title (url): CHANGES_REQUESTED");
}

#[test]
fn failed_and_merged_departures() {
    let mut snap = fixture(Mode::Pulls);
    let (mut prior, _) = step(&State::default(), &snap, 0).unwrap();
    snap.rows.clear();
    snap.local.insert("departure:a/b#7".into(), "FAILED".into());
    snap.local.insert("failed:pr:a/b#7".into(), "busy".into());
    for n in 1..=3 {
        let (next, events) = step(&prior, &snap, n).unwrap();
        assert_eq!(events.len(), usize::from(n == 3));
        assert_eq!(next.before["prs"]["a/b#7"]["departure_reads"], n);
        prior = next;
    }
    snap.local.clear();
    snap.local.insert("departure:a/b#7".into(), "MERGED".into());
    let (next, events) = step(&prior, &snap, 4).unwrap();
    assert!(next.before["prs"]["a/b#7"].is_null());
    assert!(
        events
            .iter()
            .any(|e| e.text == "MERGED a/b#7 owner=? Title")
    );
    assert!(events.iter().any(|e| e.text == "PULLS READFAIL cleared"));
}

#[test]
fn open_departures_leave_the_probe_set_after_a_complete_search() {
    let mut snap = fixture(Mode::Pulls);
    let (prior, _) = step(&State::default(), &snap, 0).unwrap();
    snap.rows.clear();
    snap.local.insert("failed:github:0".into(), "busy".into());
    let (partial, _) = step(&prior, &snap, 1).unwrap();
    assert!(partial.before["prs"]["a/b#7"].is_object());
    snap.local.clear();
    snap.local.insert("departure:a/b#7".into(), "OPEN".into());
    let (next, alerts) = step(&partial, &snap, 2).unwrap();
    assert!(next.before["prs"]["a/b#7"].is_null());
    assert!(alerts.iter().all(|a| a.reason == "clear"));
}

#[test]
fn first_owner_failure_is_reported() {
    let mut snap = fixture(Mode::Pulls);
    snap.local
        .insert("failed:owners".into(), "missing agent list".into());
    let (state, alerts) = step(&State::default(), &snap, 1).unwrap();
    assert_eq!(state.before["captured_utc"], 1);
    assert!(alerts.iter().any(|a| a.text == "PULLS READFAIL owners"));
    assert_eq!(step(&state, &snap, 2).unwrap().1, Vec::new());
}

#[test]
fn first_failed_search_marks_list_unreadable_without_readfail_alert() {
    let mut snap = fixture(Mode::Pulls);
    snap.rows.clear();
    snap.local.insert("failed:github:0".into(), "down".into());
    let (first, events) = step(&State::default(), &snap, 0).unwrap();
    assert_eq!(first.before["unreadable"], json!(["github:0"]));
    assert!(!events.iter().any(|e| e.text.contains("READFAIL")));
}
