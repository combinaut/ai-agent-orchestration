use super::*;

fn default_limits() -> BTreeMap<&'static str, f64> {
    BTreeMap::from([
        ("free", 20.0),
        ("swap", 1024.0),
        ("load", 40.0),
        ("files", 150_000.0),
        ("procs", 1300.0),
    ])
}

fn sample_metrics() -> BTreeMap<&'static str, Option<f64>> {
    BTreeMap::from([
        ("free", Some(60.0)),
        ("swap", Some(512.0)),
        ("load", Some(4.0)),
        ("load5", Some(3.2)),
        ("files", Some(18_400.0)),
        ("procs", None),
    ])
}

#[test]
fn bars_reflect_warning_limits_with_expected_text() {
    let (snap, metrics, limits) = (UsageSnapshot::default(), sample_metrics(), default_limits());
    let slots = vec!["tooling-screen2".into()];
    let out = project(&MachineInputs {
        snapshot: &snap,
        providers: &[Provider::Claude],
        avoided: &[],
        metrics: &metrics,
        limits: &limits,
        slots: Some(&slots),
        max_slots: 4,
        watchers: WatcherHealth::Fresh,
        now_utc: 1_767_180_000,
    });
    let expected = [
        (0, "60% free · warns below 20%", Some(50)),
        (1, "512 MB · warns above 1 GB", Some(50)),
        (3, "18,400 · warns above 150,000", Some(12)),
        (4, "Unavailable", None),
        (5, "1 of 4 · warns above 4", Some(25)),
    ];
    for (idx, text, pct) in expected {
        assert_eq!(out.host[idx].value_text, text);
        assert_eq!(out.host[idx].bar.map(|b| b.pct), pct);
    }
    assert_eq!(out.usage[0].value_text, "Unknown");
    assert!(out.usage[0].bar.is_none());
}

#[test]
fn bars_disappear_when_limits_are_missing() {
    let (snap, metrics, no_limits) = (UsageSnapshot::default(), sample_metrics(), BTreeMap::new());
    let slots = vec!["tooling-screen2".into()];
    let out = project(&MachineInputs {
        snapshot: &snap,
        providers: &[],
        avoided: &[],
        metrics: &metrics,
        limits: &no_limits,
        slots: Some(&slots),
        max_slots: 0,
        watchers: WatcherHealth::Fresh,
        now_utc: 1_767_180_000,
    });
    assert!(out.host.iter().all(|m| m.bar.is_none()));
    assert_eq!(out.host[1].value_text, "512 MB");
}

#[test]
fn caps_slot_names_at_eight_and_tracks_stale_transition() {
    let snap = UsageSnapshot::default();
    let metrics = BTreeMap::from([("swap", Some(1536.0))]);
    let limits = default_limits();
    let slots: Vec<String> = (0..12).map(|i| format!("job-{i}")).collect();
    let live = project(&MachineInputs {
        snapshot: &snap,
        providers: &[],
        avoided: &[],
        metrics: &metrics,
        limits: &limits,
        slots: Some(&slots),
        max_slots: 4,
        watchers: WatcherHealth::Stale(vec!["pulls".into()]),
        now_utc: 1000,
    });
    assert_eq!(live.active_slots.len(), MAX_SLOTS_SHOWN);
    assert_eq!(live.slots_omitted, 4);
    assert_eq!(live.host[1].bar.unwrap().level, BarLevel::Over);
    let stale = mark_stale(&live, 1200);
    assert_eq!(stale.status, MachineStatus::Stale { last_ok_utc: 1000 });
    assert!(!live.same_view(&stale));
}

#[test]
fn pressure_matches_watcher_at_and_across_limits() {
    for (free, swap, count, level) in [
        (20., 1024., 4, BarLevel::Normal),
        (19., 1025., 5, BarLevel::Over),
    ] {
        let slots = vec![String::new(); count];
        let rows = host::project_host(
            &BTreeMap::from([("free", Some(free)), ("swap", Some(swap))]),
            &default_limits(),
            Some(&slots),
            4,
        );
        assert!(
            [0, 1, 5]
                .into_iter()
                .all(|i| rows[i].bar.unwrap().level == level)
        );
    }
}

#[test]
fn unknown_pace_has_no_percentage_alarm() {
    let row = project_usage_row(
        Provider::Claude,
        &Window {
            used: Some(98.6),
            ..Window::default()
        },
        1000.,
        None,
    );
    assert_eq!(row.value_text, "98.6% used · 1.4% left");
    assert_eq!(row.bar.unwrap().level, BarLevel::Normal);
}
