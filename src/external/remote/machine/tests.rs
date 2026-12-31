mod recovery;
use super::*;
use crate::domain::remote::machine::MachineStatus;
use std::{fs, os::unix::fs::PermissionsExt};

fn setup_home() -> (tempfile::TempDir, Paths) {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().as_os_str().to_os_string();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.clone())).unwrap();
    fs::create_dir_all(paths.claude.usage_dir()).unwrap();
    fs::create_dir_all(paths.orch.state("watchers")).unwrap();
    (root, paths)
}

fn test_values() -> Values {
    let mut cfg = Values::default();
    cfg.insert("ORCH_PROVIDERS", "claude,codex".into());
    cfg.insert("ORCH_HOST_PRESSURE_MIN_PCT", "20".into());
    cfg.insert("ORCH_HOST_SWAP_MAX_MB", "1024".into());
    cfg.insert("ORCH_HOST_PROCS_MAX", "1300".into());
    cfg.insert("ORCH_HOST_FILES_MAX", "150000".into());
    cfg.insert("ORCH_HOST_LOAD_MAX", "40".into());
    cfg.insert("ORCH_HEAVY_SLOTS_MAX", "4".into());
    cfg.insert("ORCH_WATCHERS_SERVICE", "0".into());
    cfg
}

#[test]
fn collects_usage_host_slots_and_watchers_strictly_read_only() {
    let (_root, paths) = setup_home();
    let cfg = test_values();
    let usage_dir = paths.claude.usage_dir();
    fs::write(
        usage_dir.join("usage-cache.json"),
        r#"{"limits":{"claude":[]}}"#,
    )
    .unwrap();
    fs::set_permissions(&usage_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let metrics = BTreeMap::from([
        ("free", Some(55.0)),
        ("swap", Some(512.0)),
        ("load", Some(2.4)),
        ("load5", Some(1.9)),
        ("files", Some(12_000.0)),
        ("procs", Some(320.0)),
    ]);
    let snap = Readings::default().collect_with_metrics(&paths, &cfg, &metrics, 1_767_180_000);
    fs::set_permissions(&usage_dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(snap.status, MachineStatus::Live);
    assert_eq!(snap.usage.len(), 2);
    assert_eq!(snap.host[1].value_text, "512 MB · warns above 1 GB");
    assert_eq!(snap.watchers, WatcherHealth::Disabled);
}

#[test]
fn damaged_usage_keeps_host_readings() {
    let (_root, paths) = setup_home();
    let cfg = test_values();
    fs::write(paths.claude.usage_dir().join("usage-cache.json"), "{bad").unwrap();
    let metrics = BTreeMap::from([("swap", Some(100.0))]);
    let snap = Readings::default().collect_with_metrics(&paths, &cfg, &metrics, 1000);
    assert!(snap.failures.contains(&("AI usage", 1000)));
    assert!(snap.host[1].value_text.contains("100 MB"));
}

#[test]
fn stale_watcher_heartbeats_are_listed_without_writing() {
    let (_root, paths) = setup_home();
    let mut cfg = test_values();
    cfg.insert("ORCH_WATCHERS_SERVICE", "1".into());
    fs::write(paths.orch.state("watchers").join("host.heartbeat"), "bad").unwrap();
    let metrics = BTreeMap::from([("swap", Some(100.0))]);
    let snap = Readings::default().collect_with_metrics(&paths, &cfg, &metrics, 1000);
    assert!(matches!(snap.watchers, WatcherHealth::Stale(ref names) if !names.is_empty()));
}

#[test]
fn last_values_survive_independent_failures_and_recover() {
    let (_root, paths) = setup_home();
    let cfg = test_values();
    let file = paths.claude.usage_dir().join("usage-cache.json");
    let slot = slot_dir(&paths, &cfg).join("Harbor");
    fs::create_dir_all(slot.parent().unwrap()).unwrap();
    let mut cache = Readings::default();
    let mut poll = |now, free, swap| {
        cache.collect_with_metrics(
            &paths,
            &cfg,
            &BTreeMap::from([("free", free), ("swap", Some(swap))]),
            now,
        )
    };
    for now in [1000, 1010] {
        fs::write(
            &file,
            r#"{"limits":{"claude":[{"label":"Weekly","used":12,"observed":999}]}}"#,
        )
        .unwrap();
        fs::write(&slot, std::process::id().to_string()).unwrap();
        let live = poll(now, Some(70.), 512.);
        assert_eq!(live.active_slots, ["Harbor"]);
        assert!(
            !live
                .failures
                .iter()
                .any(|(s, _)| matches!(*s, "AI usage" | "Memory" | "Heavy test runs"))
        );
        fs::write(&slot, "?").unwrap();
        check_partial(&file, now, &live, || poll(now + 1, None, 256.));
    }
}
fn check_partial(
    file: &std::path::Path,
    now: u64,
    live: &super::MachineSnapshot,
    mut poll: impl FnMut() -> super::MachineSnapshot,
) {
    for bad in ["{", "{}", "", r#"{"limits":{"claude":[{}]}}"#] {
        fs::write(file, bad).unwrap();
        let partial = poll();
        assert_eq!(partial.usage, live.usage);
        assert_eq!(partial.host[0], live.host[0]);
        assert_eq!(partial.active_slots, live.active_slots);
        assert!(partial.host[1].value_text.starts_with("256 MB"));
        assert!(
            ["Memory", "Heavy test runs", "AI usage"]
                .into_iter()
                .all(|name| partial.failures.contains(&(name, now + 1)))
        );
    }
}
