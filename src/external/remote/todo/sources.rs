use super::*;
use std::fs;
fn poll(cache: &mut Readings, paths: &Paths, live: Option<Live>, now: u64) -> TodoSnapshot {
    cache.collect(
        paths,
        Some((&Values::default(), NameFormat::default())),
        live,
        now,
    )
}

#[test]
fn missing_output_after_a_wait_stays_stale_until_republished() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("todo");
    fs::create_dir_all(&dir).unwrap();
    let output = dir.join("user-todo.md");
    let mut cache = Readings::default();
    let mut read = |now| {
        poll(
            &mut cache,
            &paths,
            Some(Live::read(&paths, &mut []).unwrap()),
            now,
        )
    };
    assert!(!read(1).is_stale());
    fs::write(&output, "## Harbor\n- Wait\n").unwrap();
    assert_eq!(read(2).total_count(), 1);
    fs::remove_file(&output).unwrap();
    assert_eq!(read(3).failures, [("To-do files", 3)]);
    assert_eq!(read(4).questions[0].title, "Wait");
    fs::write(output, "Nothing waits on you.\n").unwrap();
    assert!(!read(5).is_stale());
}

#[test]
fn watcher_failures_recover_independently() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("watchers");
    fs::create_dir_all(&dir).unwrap();
    let mut cache = Readings::default();
    let mut poll = |now| {
        cache.collect(
            &paths,
            Some((&Values::default(), NameFormat::default())),
            Some(Live::read(&paths, &mut []).unwrap()),
            now,
        )
    };
    let touch = |name: &str, at| {
        fs::File::create(dir.join(format!("{name}.heartbeat")))
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(at))
            .unwrap();
    };
    touch("todo", 1000);
    touch("workers", 1);
    let fresh = poll(901);
    let late = poll(902);
    assert!(!fresh.is_stale());
    assert!(late.is_stale());
    assert!(!fresh.same_view(&late));
    assert_eq!(late.failures, [("Worker watcher", 902)]);
    assert_eq!(poll(1901).failures.len(), 2);
    touch("workers", 1902);
    assert_eq!(poll(1902).failures, [("To-do watcher", 1901)]);
    touch("todo", 1903);
    assert!(!poll(1903).is_stale());
    fs::remove_file(dir.join("workers.heartbeat")).unwrap();
    assert!(poll(1904).is_stale());
}

#[test]
fn invalid_settings_never_read_default_waits() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("todo");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("user-todo.md"), "## Harbor\n- Wrong list\n").unwrap();
    let mut cache = Readings::default();
    let snap = cache.collect(&paths, None, None, 1);
    assert!(snap.failures.contains(&("Settings", 1)));
    assert_eq!(snap.total_count(), 0);
    let output = dir.join("custom.md");
    fs::write(&output, "## Harbor\n- Right list\n").unwrap();
    let values = Values::from([("ORCH_USER_TODO_OUTPUT", output.display().to_string())]);
    let valid = cache.collect(&paths, Some((&values, NameFormat::default())), None, 2);
    assert_eq!(valid.questions[0].title, "Right list");
    let stale = cache.collect(&paths, None, None, 3);
    assert_eq!(stale.questions, valid.questions);
    assert!(stale.failures.contains(&("Settings", 3)));
}
