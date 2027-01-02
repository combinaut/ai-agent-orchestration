use super::*;
use serde_json::json;
use std::{fs, time::Duration};

const SID: &str = "aa887766-1111-4000-8000-111111111111";

#[test]
fn wake_quotes_the_program_and_numbers_retries() {
    let path = Path::new("/tmp/owner's bin/orch");
    for attempt in 1..=3 {
        let text = wake(path, SID, attempt).unwrap();
        let lines = text.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], format!("orch inbox {SID}"));
        assert_eq!(
            lines[1].ends_with(&format!("(bell {attempt})")),
            attempt > 1
        );
        let command = lines[2].strip_prefix("Run once: ").unwrap();
        assert_eq!(
            shell_words::split(command).unwrap(),
            ["/tmp/owner's bin/orch", "remote", "take", SID]
        );
        assert!(lines[3].contains("From the owner's phone:"));
    }
    assert!(wake(path, "bad; command", 1).is_none());
}

fn record(dir: &Path, pid: u32) {
    let row = json!({"pid":pid,"sessionId":SID,"startedAt":1,"messagingSocketPath":format!("/tmp/cc-socks/{pid}.sock")});
    fs::write(dir.join(format!("{pid}.json")), row.to_string()).unwrap();
}

#[test]
fn duplicate_records_leave_the_route_unknown() {
    let dir = tempfile::tempdir().unwrap();
    record(dir.path(), 1);
    record(dir.path(), 2);
    assert!(
        Index::default()
            .find(dir.path(), Uuid::parse_str(SID).unwrap(), Instant::now())
            .is_err()
    );
}

#[test]
fn scan_is_shared_until_five_seconds_and_recovers_from_overflow() {
    let dir = tempfile::tempdir().unwrap();
    let index = Index::default();
    let start = Instant::now();
    let id = Uuid::parse_str(SID).unwrap();
    let find = |seconds, id| index.find(dir.path(), id, start + Duration::from_secs(seconds));
    for i in 1..=512 {
        fs::write(dir.path().join(format!("{i}.json")), "{}").unwrap();
    }
    assert!(find(0, id).is_err());
    for i in 257..=512 {
        fs::remove_file(dir.path().join(format!("{i}.json"))).unwrap();
    }
    record(dir.path(), 1);
    assert!(find(4, Uuid::nil()).is_err());
    assert!(find(5, id).unwrap().is_some());
    record(dir.path(), 2);
    assert!(find(9, id).unwrap().is_some());
    assert!(find(10, id).is_err());
}
