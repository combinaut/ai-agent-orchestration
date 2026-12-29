use super::*;

fn reviewing() -> Snapshot {
    let mut s = super::tests::idle();
    s.checks.insert(
        "p1".into(),
        Some(watch::branch::Open {
            any: true,
            requested: true,
        }),
    );
    s
}

#[test]
fn short_turn_keeps_review_wait() {
    let mut s = reviewing();
    let (old, _) = step(&State::default(), &s, 0);
    let checks = std::mem::take(&mut s.checks);
    s.roster.rows[0].seq = "2".into();
    let (old, events) = step(&old, &s, 1);
    assert_eq!(events, Vec::new());
    s.roster.rows[0].status = "working".into();
    let (old, events) = step(&old, &s, 2);
    assert_eq!(events, Vec::new());
    s.roster.rows[0].status = "done".into();
    let (old, events) = step(&old, &s, 3);
    assert_eq!(events, Vec::new());
    s.checks = checks;
    assert_eq!(step(&old, &s, 604).1, Vec::new());
}

#[test]
fn finished_review_rearms_delivery() {
    let s = reviewing();
    let (old, _) = step(&State::default(), &s, 0);
    let mut finished = super::tests::idle();
    finished
        .checks
        .insert("p1".into(), Some(watch::branch::Open::default()));
    let (old, events) = step(&old, &finished, 600);
    assert_eq!(events[0].reason, "clear");
    let (_, events) = step(&old, &s, 1200);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].owner.as_deref(), Some("w1"));
    assert_eq!(events[0].reason, "start");
    assert_eq!(
        events[0].text,
        "WORKER REVIEW p1 owner=w1 waiting on review"
    );
}

#[test]
fn idle_requires_confirmed_absence() {
    let mut s = super::tests::idle();
    let (old, _) = step(&State::default(), &s, 0);
    let fired = |s: &Snapshot| {
        step(&old, s, 7201)
            .1
            .into_iter()
            .any(|a| a.owner.as_deref() == Some("w1") && a.text == "WORKER IDLE p1 owner=w1")
    };
    assert!(!fired(&s));
    s.checks
        .insert("p1".into(), Some(watch::branch::Open::default()));
    assert!(fired(&s));
}
