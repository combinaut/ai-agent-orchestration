use super::*;
#[test]
fn teardown_attempts_route_before_stopping_listener_even_on_error() {
    let closed = std::cell::Cell::new(false);
    let result = finish(
        || {
            closed.set(true);
            Err(io::Error::other("off incomplete"))
        },
        || assert!(closed.get()),
    );
    assert!(result.is_err());
}

use super::running::still_paired;
use crate::domain::remote::DeviceName;
#[test]
fn locking_out_the_last_paired_phone_clears_its_confirmation() {
    let first = "Phone 1".parse().unwrap();
    let last: DeviceName = "Phone 2".parse().unwrap();
    let paired = still_paired(Some(last.clone()), [&first, &last].into_iter());
    assert!(paired.is_some());
    let paired = still_paired(paired, std::iter::once(&first));
    assert!(paired.is_none());
}

#[test]
fn expired_name_prompt_explains_how_to_reopen() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("remote")).unwrap();
    let service = std::os::unix::net::UnixListener::bind(folder.path("ui")).unwrap();
    let window = control::Window::attach(&folder).unwrap();
    drop(service.accept().unwrap());
    let error = window
        .ask(control::Request::Issue("Phone".into()))
        .err()
        .unwrap();
    assert!(error.to_string().contains("Esc"));
    assert!(error.to_string().contains("orch remote"));
}

#[test]
fn only_an_unused_expired_code_renews() {
    use crate::domain::remote::{Code, Pairing};
    use std::time::Duration;
    let code = Code::from_random(&[0; 8]).unwrap();
    let typed = code.to_string();
    let mut pair = Pairing::new(Some((code, "Phone".parse().unwrap())), Duration::ZERO);
    assert!(!pair.expired(Duration::from_secs(299)));
    assert!(pair.expired(Duration::from_secs(300)));
    assert!(pair.redeem(&typed, Duration::ZERO).is_ok());
    assert!(!pair.expired(Duration::from_secs(300)));
}

#[test]
fn a_stalled_service_times_out() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("remote")).unwrap();
    let service = std::os::unix::net::UnixListener::bind(folder.path("ui")).unwrap();
    let window = control::Window::attach(&folder).unwrap();
    let _peer = service.accept().unwrap();
    assert!(window.ask(control::Request::View).is_err());
}

#[test]
fn one_control_window_at_a_time() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("remote")).unwrap();
    let first = control::claim(&folder).unwrap();
    assert!(control::claim(&folder).is_err());
    drop(first);
    assert!(control::claim(&folder).is_ok());
}

#[test]
fn a_guide_without_session_status_needs_a_restart() {
    use std::io::Write;
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("remote")).unwrap();
    let socket = std::os::unix::net::UnixListener::bind(folder.path("ui")).unwrap();
    let window = control::Window::attach(&folder).unwrap();
    let (mut peer, _) = socket.accept().unwrap();
    let reply = serde_json::json!({"Ok":{
        "origin":"https://mac.demo.ts.net","login":"user@example.org",
        "progress":{"page":false,"wrong":false,"stage":"Waiting"},
        "remaining":0,"percent":0,"code":null
    }})
    .to_string();
    peer.write_all(&u16::try_from(reply.len()).unwrap().to_be_bytes())
        .unwrap();
    peer.write_all(reply.as_bytes()).unwrap();
    assert!(window.ask(control::Request::View).is_err());
}

#[test]
fn upload_startup_cleans_orphans() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("remote")).unwrap();
    let dir = Folder::open(folder.path("uploads")).unwrap();
    let path = dir.path("aa887766-1111-4000-8000-111111111111.part");
    std::fs::write(&path, b"a").unwrap();
    let (app, _) = application(&folder, Site::new(8080, None).unwrap()).unwrap();
    app.agents.stop();
    assert!(!path.exists());
}

#[test]
fn upload_cleanup_failure_disables_writes_until_restart() {
    use crate::external::remote::log::uploads::{Key, Operation};
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("remote")).unwrap();
    std::fs::write(folder.path("uploads"), b"blocked").unwrap();
    let (app, log) = application(&folder, Site::new(8080, None).unwrap()).unwrap();
    app.agents.stop();
    std::fs::remove_file(folder.path("uploads")).unwrap();
    let key = Key {
        device: crate::domain::remote::DeviceId::from_random([1; 16]),
        draft: "draft".into(),
        item: "item".into(),
    };
    let start = log.start(key, Operation::Upload("a.pdf".into(), 1));
    assert!(matches!(
        start,
        Err(axum::http::StatusCode::INSUFFICIENT_STORAGE)
    ));
}
