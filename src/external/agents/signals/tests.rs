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
