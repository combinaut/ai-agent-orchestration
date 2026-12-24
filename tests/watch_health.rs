//! Coordinator watcher health checks with isolated state.
use std::{
    fs,
    process::Command,
    time::{Duration, SystemTime},
};

#[test]
fn coordinator_check_requires_current_producers_even_with_a_live_feed() {
    let home = tempfile::tempdir().unwrap();
    let state = home.path().join(".orch/state/watchers");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("coordinator-feed.monitor"), "").unwrap();
    let check = || {
        Command::new(env!("CARGO_BIN_EXE_orch"))
            .env_clear()
            .env("HOME", home.path())
            .args(["doctor", "--check", "watchers"])
            .output()
            .unwrap()
    };
    let missing = check();
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("inbox"));
    for producer in [
        "context", "workers", "host", "hog", "balance", "todo", "answers", "inbox",
    ] {
        fs::write(state.join(format!("{producer}.heartbeat")), "").unwrap();
    }
    assert!(check().status.success());
    fs::File::open(state.join("inbox.heartbeat"))
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
    assert!(String::from_utf8_lossy(&check().stderr).contains("(inbox)"));
}
