use super::*;
#[test]
fn each_configured_watcher_contributes_to_freshness() {
    let (_root, paths) = setup_home();
    let mut cfg = test_values();
    cfg.insert("ORCH_WATCHERS_SERVICE", "1".into());
    cfg.insert("ORCH_PR_AUTHOR", "example".into());
    let dir = paths.orch.state("watchers");
    let names = [
        "context", "workers", "hog", "balance", "host", "audit", "pulls", "todo", "answers",
        "inbox",
    ];
    let mut cache = Readings::default();
    let mut poll = || {
        cache.health(
            &paths,
            &cfg,
            crate::external::remote::clock::since_1970(),
            &mut vec![],
        )
    };
    assert_eq!(poll(), WatcherHealth::Unavailable);
    for name in names {
        fs::write(dir.join(format!("{name}.heartbeat")), "").unwrap();
    }
    check_clock(&paths, &cfg);
    for name in names {
        let path = dir.join(format!("{name}.heartbeat"));
        assert_eq!(poll(), WatcherHealth::Fresh);
        fs::remove_file(&path).unwrap();
        assert_eq!(poll(), WatcherHealth::Stale(vec![name.to_owned()]));
        fs::write(&path, "").unwrap();
    }
    assert_eq!(poll(), WatcherHealth::Fresh);
}

#[test]
fn missing_slots_are_empty_and_missing_usage_retains_the_last_reading() {
    let (_root, paths) = setup_home();
    let cfg = test_values();
    let file = paths.claude.usage_dir().join("usage-cache.json");
    let slots = slot_dir(&paths, &cfg);
    let mut cache = Readings::default();
    let mut poll = |t| cache.collect_with_metrics(&paths, &cfg, &BTreeMap::new(), t);
    let first = poll(1000);
    assert!(
        !first
            .failures
            .iter()
            .any(|(s, _)| matches!(*s, "AI usage" | "Heavy test runs"))
    );
    fs::create_dir_all(&slots).unwrap();
    fs::write(
        &file,
        r#"{"limits":{"claude":[{"label":"Weekly","used":12,"observed":999}]}}"#,
    )
    .unwrap();
    let loaded = poll(1001);
    assert!(loaded.usage[0].value_text.contains("12.0%"));
    fs::remove_file(file).unwrap();
    fs::remove_dir(slots).unwrap();
    let gone = poll(1002);
    assert_eq!(gone.usage, loaded.usage);
    assert!(gone.failures.contains(&("AI usage", 1002)));
    assert!(!gone.failures.contains(&("Heavy test runs", 1002)));
}

#[test]
fn slots_skip_directories() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("folder")).unwrap();
    assert_eq!(sources::slots(dir.path()), Some(vec![]));
}

#[test]
fn slots_skip_dead_processes() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("gone"), i32::MAX.to_string()).unwrap();
    assert_eq!(sources::slots(dir.path()), Some(vec![]));
}

fn check_clock(paths: &Paths, cfg: &Values) {
    let dir = paths.orch.state("watchers");
    let stamp = crate::external::remote::reading::heartbeat(&dir.join("inbox.heartbeat")).unwrap();
    assert_ne!(
        sources::watchers(paths, cfg, stamp - 3600),
        WatcherHealth::Fresh
    );
    assert_eq!(
        sources::watchers(paths, cfg, stamp - 1),
        WatcherHealth::Fresh
    );
}

#[test]
fn unreadable_slots_are_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("slots");
    fs::write(&file, "bad").unwrap();
    assert_eq!(sources::slots(&file), None);
}

#[test]
fn hidden_slots_do_not_count() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".lock"), std::process::id().to_string()).unwrap();
    assert_eq!(sources::slots(dir.path()), Some(vec![]));
}
