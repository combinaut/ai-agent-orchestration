use super::super::{Error, step, transitions::fixture};
use super::*;

#[test]
fn failures_and_deferred_reviews_survive_rotation() {
    let mut snap = fixture(Mode::Prs);
    let mut row = snap.rows.remove("pr").unwrap();
    let mut old = State::default();
    for n in 0..21 {
        old.active.insert(format!("id:{n:02}"), String::new());
    }
    row["state"] = "MERGED".into();
    row["id"] = "01".into();
    let mut seen = vec![];
    review(&mut snap, &old, |id| {
        seen.push(id.to_owned());
        if id == "01" {
            return Some(Ok(row.clone()));
        }
        Some(Err(Error::Invalid("unreadable".into())))
    });
    assert_eq!(seen.len(), 10);
    let (next, alerts) = step(&old, &snap, 0).unwrap();
    assert_eq!(next.active.len(), 20);
    assert!(!next.active.contains_key("id:01"));
    assert!(!next.since.contains_key("id:01"));
    assert_eq!(next.before["url"]["state"], "MERGED");
    let failures = alerts
        .iter()
        .filter(|a| a.text.starts_with("READFAIL departure "));
    assert_eq!(failures.count(), 9);
    snap.rows.clear();
    snap.local.clear();
    review(&mut snap, &next, |id| {
        assert!(!seen.iter().any(|s| s == id));
        seen.push(id.to_owned());
        Some(Err(Error::Invalid("unreadable".into())))
    });
    assert_eq!(seen.len(), 20);
}

#[test]
fn invalid_departure_keeps_evidence() {
    let mut snap = fixture(Mode::Prs);
    let (mut old, _) = step(&State::default(), &snap, 0).unwrap();
    old.seq = 17;
    let mut row = snap.rows.remove("pr").unwrap();
    row["state"] = "unknown".into();
    review(&mut snap, &old, |_| Some(Ok(row.clone())));
    let (next, alerts) = step(&old, &snap, 1).unwrap();
    assert_eq!(next.seq, old.seq);
    assert_eq!(next.before, old.before);
    assert!(next.active.contains_key("id:pr"));
    assert!(alerts[0].text.starts_with("READFAIL departure pr"));
}

#[test]
fn only_unresolved_ids_clear_after_five_misses() {
    let mut snap = fixture(Mode::Prs);
    let (mut prior, _) = step(&State::default(), &snap, 0).unwrap();
    snap.rows.clear();
    for pass in 1..=6 {
        snap.local.clear();
        let error = if pass == 3 {
            "busy"
        } else {
            "Could not resolve to a node"
        };
        review(&mut snap, &prior, |_| {
            Some(Err(Error::Invalid(error.into())))
        });
        let (next, alerts) = step(&prior, &snap, pass).unwrap();
        assert_eq!(
            alerts.iter().any(|a| a.text.starts_with("READFAIL")),
            pass == 1
        );
        assert_eq!(next.active.contains_key("id:pr"), pass < 6);
        assert_eq!(alerts.iter().any(|a| a.reason == "clear"), pass == 6);
        prior = next;
    }
}

#[test]
fn deadline_rotates_past_open_reviews() {
    let mut snap = fixture(Mode::Prs);
    let mut row = snap.rows.remove("pr").unwrap();
    let mut old = State::default();
    for id in ["a", "b", "c"] {
        old.active.insert(format!("id:{id}"), String::new());
    }
    row["id"] = "a".into();
    let mut seen = vec![];
    review(&mut snap, &old, |id| {
        seen.push(id.to_owned());
        (id == "a").then(|| Ok(row.clone()))
    });
    assert_eq!(seen, ["a", "b"]);
    let (next, _) = step(&old, &snap, 1).unwrap();
    assert_eq!(next.active.len(), 3);
    snap.rows.clear();
    snap.local.clear();
    seen.clear();
    review(&mut snap, &next, |id| {
        seen.push(id.to_owned());
        None
    });
    assert_eq!(seen, ["b"]);
}

#[test]
fn wrong_node_does_not_replace_the_requested_review() {
    let snap = fixture(Mode::Prs);
    assert!(validate(snap.rows["pr"].clone(), "another", "").is_err());
}
