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
    fs::write(usage_dir.join("usage-cache.json"), "{}").unwrap();
    fs::set_permissions(&usage_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let metrics = BTreeMap::from([
        ("free", Some(55.0)),
        ("swap", Some(512.0)),
        ("load", Some(2.4)),
        ("load5", Some(1.9)),
        ("files", Some(12_000.0)),
        ("procs", Some(320.0)),
    ]);
    let snap = collect_with_metrics(&paths, &cfg, &metrics, 1_767_180_000).unwrap();
    fs::set_permissions(&usage_dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(snap.status, MachineStatus::Live);
    assert_eq!(snap.usage.len(), 2);
    assert_eq!(snap.host[1].value_text, "512 MB · warns at 1 GB");
    assert_eq!(snap.watchers, WatcherHealth::Disabled);
}

#[test]
fn damaged_usage_cache_returns_error_so_last_good_view_stays_stale() {
    let (_root, paths) = setup_home();
    let cfg = test_values();
    fs::write(paths.claude.usage_dir().join("usage-cache.json"), "{bad").unwrap();
    let metrics = BTreeMap::from([("swap", Some(100.0))]);
    assert!(collect_with_metrics(&paths, &cfg, &metrics, 1000).is_err());
}

#[test]
fn stale_watcher_heartbeats_are_listed_without_writing() {
    let (_root, paths) = setup_home();
    let mut cfg = test_values();
    cfg.insert("ORCH_WATCHERS_SERVICE", "1".into());
    let metrics = BTreeMap::from([("swap", Some(100.0))]);
    let snap = collect_with_metrics(&paths, &cfg, &metrics, 1000).unwrap();
    assert!(matches!(snap.watchers, WatcherHealth::Stale(ref names) if !names.is_empty()));
}
