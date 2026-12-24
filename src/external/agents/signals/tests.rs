use super::*;
use std::os::unix::fs::PermissionsExt;

#[test]
fn denied_flock() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store {
        dir: tmp.path().join("signals"),
        panel: tmp.path().join("questions"),
    };
    let ask = Ask::new(5.).unwrap();
    for err in [
        rustix::io::Errno::PERM,
        rustix::io::Errno::ACCESS,
        rustix::io::Errno::ROFS,
    ] {
        for_wait(&store, None, err.into());
        for_wait(&store, Some((&ask, true)), err.into());
    }
}
fn for_wait(store: &Store, wait: Option<(&Ask, bool)>, err: io::Error) {
    let error = store
        .lock_with(wait, |_, request| {
            assert_eq!(request.is_some(), wait.is_some());
            Err(err)
        })
        .unwrap_err();
    assert_eq!(error.status(), 73);
    assert!(matches!(error,Error::Denied(p) if p==store.panel));
}
#[test]
fn denied_cleanup() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store {
        dir: tmp.path().join("signals"),
        panel: tmp.path().join("panel"),
    };
    fs::create_dir(&store.dir).unwrap();
    fs::write(store.dir.join("id.json"), "{}").unwrap();
    fs::write(store.dir.join("id.answer"), "yes").unwrap();
    fs::set_permissions(&store.dir, fs::Permissions::from_mode(0o555)).unwrap();
    let result = store.clear("id", serde_json::json!({}));
    fs::set_permissions(&store.dir, fs::Permissions::from_mode(0o700)).unwrap();
    let error = result.unwrap_err();
    assert_eq!(error.status(), 73);
    assert!(matches!(error,Error::Denied(p) if p==store.dir));
}

#[test]
fn large_completions_fit_the_worker_reader() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store {
        dir: tmp.path().join("signals"),
        panel: tmp.path().join("panel"),
    };
    let id = serde_json::json!({"pane":"p","owner":"a","workspace":"w"});
    for n in 0..10 {
        let fields =
            serde_json::json!({"kind":"done","summary":format!("{n}{}", "x".repeat(100_000))});
        store.record(id.clone(), &fields, false).unwrap();
    }
    let path = store.dir.join(format!("pane-{}.json", digest("p")));
    let saved = crate::external::watch::read(&path, 1024 * 1024).unwrap();
    let row: Value = serde_json::from_str(&saved).unwrap();
    let events = row["done_events"].as_array().unwrap();
    assert!(events.len() < 10);
    assert_eq!(events.last().unwrap()["summary"], row["summary"]);
    let big = serde_json::json!({"kind":"done","summary":"x".repeat(600_000)});
    assert!(store.record(id, &big, false).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), saved);
}
