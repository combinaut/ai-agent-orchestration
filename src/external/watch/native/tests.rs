mod process_marks;

use super::*;

#[test]
fn coordinator_signal_kinds() {
    for kind in [
        "RECYCLE-WORKER",
        "RECYCLE-WORKER-SOFT",
        "RECYCLE-WORKER-HARD",
        "WORKER IDLE",
        "WORKER DONE",
        "WORKER QUESTION",
        "WORKER ANSWER",
        "TODO ANSWER",
    ] {
        assert!(fallback(&format!("{kind} p1 owner=w1")));
    }
    assert!(!fallback("CLOSED a/b#1 owner=w1 WORKER DONE p1"));
    assert!(!fallback("WORKER WAITING p1 owner=w1"));
}

#[test]
fn socket_must_belong_to_the_sender() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("peer.sock");
    let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let uid = getuid().as_raw();
    assert!(owned_socket(&path, uid).is_ok());
    assert!(owned_socket(&path, uid.wrapping_add(1)).is_err());
}
