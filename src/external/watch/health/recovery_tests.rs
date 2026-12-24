use super::*;
#[test]
fn failed_pass_recovers_stale_heartbeat_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path()).unwrap();
    db.outcome(Mode::Workers, true, 1).unwrap();
    db.stale(1000).unwrap();
    db.outcome(Mode::Workers, false, 1001).unwrap();
    db.outcome(Mode::Workers, true, 1002).unwrap();
    let pending = db.ready(1002).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].alert.reason, "clear");
}
#[test]
fn update_has_time_to_finish_after_its_interval() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path()).unwrap();
    db.outcome(Mode::Update, true, 1).unwrap();
    db.stale(902).unwrap();
    assert!(db.ready(902).unwrap().is_empty());
    db.stale(1022).unwrap();
    assert_eq!(db.ready(1022).unwrap().len(), 1);
}
#[test]
fn expired_quiet_checkpoint_keeps_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path()).unwrap();
    let state = crate::watchers::State {
        seq: 3,
        ..Default::default()
    };
    db.save(Mode::Answers, state, &[], 1).unwrap();
    assert_eq!(db.load(Mode::Answers, 86402).unwrap().seq, 3);
}
#[test]
fn corrupt_database_is_archived_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    std::fs::write(&path, b"broken").unwrap();
    let db = Store::open(dir.path()).unwrap();
    assert_eq!(
        db.ready(jiff::Timestamp::now().as_second()).unwrap().len(),
        1
    );
    assert!(
        std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|e| std::fs::read(e.path()).unwrap() == b"broken")
    );
}

#[test]
fn recovered_heartbeat_cancels_pending_stale_and_reports_clear() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path()).unwrap();
    db.outcome(Mode::Answers, true, 1).unwrap();
    db.stale(1000).unwrap();
    db.outcome(Mode::Answers, true, 1001).unwrap();
    let pending = db.ready(1001).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].alert.reason, "clear");
}
#[test]
fn invalid_cursor_reports_path() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path()).unwrap();
    std::fs::write(dir.path().join("coordinator-deliver.cursor"), "[]").unwrap();
    assert!(
        db.sync_cursor(1, false)
            .unwrap_err()
            .to_string()
            .contains("coordinator-deliver.cursor")
    );
}

#[test]
fn restart_grace_expires_for_missing_producers() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path()).unwrap();
    db.outcome(Mode::Answers, true, 1).unwrap();
    db.startup_grace(3601).unwrap();
    db.sync_cursor(3601, false).unwrap();
    db.stale(4501).unwrap();
    assert!(db.ready(4501).unwrap().is_empty());
    db.stale(4502).unwrap();
    assert!(
        db.ready(4502)
            .unwrap()
            .iter()
            .any(|item| item.mode == "answers")
    );
}

#[test]
fn heartbeat_file_cancels_pending_stale() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path()).unwrap();
    db.outcome(Mode::Answers, true, 1).unwrap();
    db.stale(1000).unwrap();
    let path = dir.path().join("answers.heartbeat");
    std::fs::File::create(path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1001))
        .unwrap();
    db.sync_cursor(1001, false).unwrap();
    let pending = db.ready(1001).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].alert.reason, "clear");
}

#[test]
fn missing_export_keeps_durable_sequence() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path()).unwrap();
    let state = crate::watchers::State {
        seq: 3,
        ..Default::default()
    };
    db.save(Mode::Answers, state, &[], 1).unwrap();
    std::fs::remove_file(dir.path().join("answers.json")).unwrap();
    assert_eq!(db.load(Mode::Answers, 86402).unwrap().seq, 3);
}
