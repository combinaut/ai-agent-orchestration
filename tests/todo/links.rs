use orch::todo::{Checked, LinkAction, Lookups, Resolution};
use std::collections::BTreeMap;

#[test]
fn lookup_cap_duplicates_and_deadline() {
    let waits = (0..300)
        .map(|i| format!("https://github.com/o/r/issues/{}", i / 2))
        .collect::<Vec<_>>();
    let targets = waits.iter().map(String::as_str).collect::<Vec<_>>();
    let mut plan = Lookups::new(&targets, &[], &BTreeMap::new(), 100.);
    let calls = std::iter::from_fn(|| plan.take(0.)).collect::<Vec<_>>();
    assert_eq!(calls.len(), 5);
    assert_eq!(calls[4].0, targets[8]);
    let mut plan = Lookups::new(&targets, &[], &BTreeMap::new(), 100.);
    assert_eq!(plan.take(6.), Some((targets[0], 4.)));
    assert_eq!(plan.take(10.), None);
}

#[test]
fn closed_rechecks_do_not_hide_new_waits() {
    let cache = cache_entries();
    let mut plan = Lookups::new(
        &["old", "merged", "retry", "new", "closed"],
        &["closed"],
        &cache,
        1000.,
    );
    assert_eq!(plan.take(0.), Some(("new", 10.)));
    assert_eq!(plan.take(0.), Some(("old", 10.)));
    assert_eq!(plan.take(0.), Some(("closed", 10.)));
    assert_eq!(plan.take(0.), None);
    assert_eq!(plan.cached.len(), 2);
    let mut plan = Lookups::new(&[], &["closed"], &cache, 1000.);
    assert_eq!(plan.take(0.), None);
    assert_eq!(
        Resolution::Closed.action(false, false),
        LinkAction::Announce
    );
    assert_eq!(Resolution::Open.action(true, false), LinkAction::Reopen);
    assert_eq!(Resolution::Open.action(true, true), LinkAction::Keep);
}

fn cache_entries() -> BTreeMap<String, Checked> {
    BTreeMap::from([
        (
            "closed".into(),
            Checked {
                state: Resolution::Closed,
                at: 999.,
            },
        ),
        (
            "old".into(),
            Checked {
                state: Resolution::Open,
                at: 700.,
            },
        ),
        (
            "merged".into(),
            Checked {
                state: Resolution::Merged,
                at: 0.,
            },
        ),
        (
            "retry".into(),
            Checked {
                state: Resolution::Unknown,
                at: 701.,
            },
        ),
    ])
}
