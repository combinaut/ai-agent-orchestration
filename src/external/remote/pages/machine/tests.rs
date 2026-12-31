use super::*;
use crate::{
    Provider, UsageSnapshot,
    domain::remote::machine::{MachineInputs, project, unavailable},
};
use std::{collections::BTreeMap, time::Duration};

fn sample_snapshot() -> MachineSnapshot {
    let snap = UsageSnapshot::default();
    let metrics = BTreeMap::from([
        ("free", Some(60.0)),
        ("swap", Some(512.0)),
        ("load", Some(2.4)),
        ("load5", Some(1.8)),
        ("files", Some(18_400.0)),
        ("procs", None),
    ]);
    let limits = BTreeMap::from([
        ("free", 20.0),
        ("swap", 1024.0),
        ("load", 40.0),
        ("files", 150_000.0),
        ("procs", 1300.0),
    ]);
    let slots = vec!["tooling-screen2".into()];
    project(&MachineInputs {
        snapshot: &snap,
        providers: &[Provider::Claude],
        avoided: &[],
        metrics: &metrics,
        limits: &limits,
        slots: Some(&slots),
        max_slots: 4,
        watchers: WatcherHealth::Fresh,
        now_utc: 1_767_180_000,
    })
}

#[test]
fn renders_progress_bars_only_with_limits_and_zero_inline_styles() {
    let html = fragment(&sample_snapshot());
    assert!(html.contains("id=\"machine-root\""));
    assert!(html.contains("512 MB · warns above 1 GB"));
    assert!(html.contains("<progress class=\"bar\" value=\"50\" max=\"100\">"));
    assert!(html.contains("All fresh"));
    assert!(!html.contains("Run orch doctor"));
    assert!(!html.contains("style="));
    assert!(html.len() <= MAX_MACHINE_FRAGMENT_BYTES);
    assert_eq!(html.matches("<progress ").count(), 5);
}

#[test]
fn omits_progress_bar_when_metric_has_no_limit() {
    let snap = UsageSnapshot::default();
    let metrics = BTreeMap::from([("swap", Some(512.0))]);
    let empty_limits = BTreeMap::new();
    let out = project(&MachineInputs {
        snapshot: &snap,
        providers: &[],
        avoided: &[],
        metrics: &metrics,
        limits: &empty_limits,
        slots: None,
        max_slots: 0,
        watchers: WatcherHealth::Disabled,
        now_utc: 1_767_180_000,
    });
    let html = fragment(&out);
    assert!(!html.contains("<progress"));
    assert!(html.contains("Watchers disabled"));
}

#[test]
fn unavailable_and_full_page_render_distinctly_without_buttons() {
    let u = fragment(&unavailable(1_767_180_000));
    assert!(u.contains("Machine data unavailable"));
    assert!(!u.contains("All fresh"));
    let signed = Signed {
        csrf: "tok",
        left: Duration::from_secs(200),
    };
    let snap = sample_snapshot();
    let full = page(&signed, &snap, 2, fragment(&snap)).into_string();
    assert!(full.contains("id=\"d\""));
    assert!(full.contains("512 MB · warns above 1 GB"));
    assert!(!full.contains("<button"));
}

#[test]
fn usage_dates_and_avoidance_appear_in_both_columns() {
    let mut snap = sample_snapshot();
    snap.usage[0].reset_utc = Some(86_400);
    snap.usage[0].avoided_until_utc = Some(172_800);
    for html in [detail_html(&snap).into_string(), fragment(&snap)] {
        assert!(html.contains("Avoiding until"));
        assert!(html.contains("1970-01-02 00:00 UTC"));
        assert!(html.contains("1970-01-03 00:00 UTC"));
    }
}

#[test]
fn stale_watchers_have_matching_detail_and_card_labels() {
    let mut snap = sample_snapshot();
    for (names, label) in [
        (vec![], "Some watchers stale"),
        (vec!["inbox".into()], "Stale: inbox"),
    ] {
        snap.watchers = WatcherHealth::Stale(names);
        let html = fragment(&snap);
        assert!(html.contains("Run orch doctor"));
        assert!(html.contains(label));
        assert!(detail_html(&snap).into_string().contains(label));
    }
}

#[test]
fn stale_fresh_reading_has_no_green_dot() {
    let snap = crate::domain::remote::machine::mark_stale(&sample_snapshot(), 2);
    let html = fragment(&snap);
    assert!(!html.contains("<i class=\"g\""));
    assert!(html.contains("Last known fresh"));
}
