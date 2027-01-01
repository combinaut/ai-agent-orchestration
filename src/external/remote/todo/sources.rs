use super::*;
use std::fs;

fn poll_empty(paths: &Paths) -> impl FnMut(u64) -> TodoSnapshot + '_ {
    let mut cache = Readings::default();
    move |now| {
        poll(
            &mut cache,
            paths,
            Some(Live::read(paths, &mut []).unwrap()),
            now,
        )
    }
}

#[test]
fn missing_output_after_a_wait_stays_stale_until_republished() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("todo");
    fs::create_dir_all(&dir).unwrap();
    let output = dir.join("user-todo.md");
    let mut read = poll_empty(&paths);
    assert!(is_fresh(&read(1)));
    fs::write(&output, "## Harbor\n- Wait\n").unwrap();
    assert_eq!(read(2).shown_count(), 1);
    fs::remove_file(&output).unwrap();
    assert_eq!(read(3).failures, [("To-do files", 3)]);
    assert_eq!(read(4).questions[0].title, "Wait");
    fs::write(output, "Nothing waits on you.\n").unwrap();
    assert!(is_fresh(&read(5)));
}

#[test]
fn watcher_failures_recover_independently() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| tmp.path().into())).unwrap();
    let dir = paths.orch.state("watchers");
    fs::create_dir_all(&dir).unwrap();
    let mut poll = poll_empty(&paths);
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
    assert!(is_fresh(&fresh));
    assert!(!is_fresh(&late));
    assert!(!fresh.same_view(&late));
    assert_eq!(late.failures, [("Worker watcher", 902)]);
    assert_eq!(poll(1901).failures.len(), 2);
    touch("workers", 1902);
    assert_eq!(poll(1902).failures, [("To-do watcher", 1901)]);
    touch("todo", 1903);
    assert!(is_fresh(&poll(1903)));
    fs::remove_file(dir.join("workers.heartbeat")).unwrap();
    assert!(!is_fresh(&poll(1904)));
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
    assert_eq!(snap.shown_count(), 0);
    let output = dir.join("custom.md");
    fs::write(&output, "## Harbor\n- Right list\n").unwrap();
    let values = Values::from([("ORCH_USER_TODO_OUTPUT", output.display().to_string())]);
    let valid = cache.collect(&paths, Some((&values, NameFormat::default())), None, 2);
    assert_eq!(valid.questions[0].title, "Right list");
    let stale = cache.collect(&paths, None, None, 3);
    assert_eq!(stale.questions, valid.questions);
    assert!(stale.failures.contains(&("Settings", 3)));
}
