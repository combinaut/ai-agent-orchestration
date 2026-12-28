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
