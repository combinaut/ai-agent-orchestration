use super::super::load;
use super::*;
use std::fs;

fn fixture(text: &str) -> (tempfile::TempDir, Files, Row, Submission) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let files = Files {
        status: root.into(),
        state: root.join("state.json"),
        output: root.join("output.md"),
        queue: root.join("answers"),
        questions: root.join("questions"),
    };
    fs::write(
        root.join("Travel.md"),
        format!("## Waits on the user\n- {text}\n"),
    )
    .unwrap();
    let markdown = format!("## Travel.md\n- {text}\n");
    fs::write(&files.output, &markdown).unwrap();
    let key = format!("Travel.md\0{text}");
    let state = json!({"first_seen":{(key):1}});
    fs::write(&files.state, state.to_string()).unwrap();
    let row = load(&files.state).unwrap().rows(&markdown).remove(0);
    let request = Submission {
        id: stable_id("w", &wait_key(&row)),
        version: answer::version(&row),
        request_id: Some("a".repeat(32)),
        choice: Some(1),
        text: None,
    };
    (temp, files, row, request)
}

#[test]
fn lost_reply_replays_only_the_same_device_and_answer() {
    let (_dir, files, row, mut request) = fixture("Which day? [1: Today] [2: Tomorrow] -> Team");
    files.submit(&request, "Blue", true, || true).unwrap();
    files.submit(&request, "Blue", false, || true).unwrap();
    assert_eq!(files.submit(&request, "Red", true, || true), Err(Answered));
    request.choice = Some(2);
    assert_eq!(files.submit(&request, "Blue", true, || true), Err(Reused));
    assert!(files.remove(&row, Some("Other")).is_err());
    let records = files.records().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["answer"], "Today");
    assert_eq!(records[0]["origin"]["device"], "Blue");
    assert!(load(&files.state).unwrap().dismissed.contains(&row.id));
}

#[test]
fn edit_between_display_and_submit_rejects_the_old_answer() {
    let (_dir, files, _, request) = fixture("Ship? [1: Yes]");
    fs::write(
        files.status.join("Travel.md"),
        "## Waits on the user\n- Ship? [1: No]",
    )
    .unwrap();
    assert_eq!(files.submit(&request, "Blue", true, || true), Err(Changed));
    assert_eq!(files.records().unwrap().len(), 0);
}

#[test]
fn concurrent_panel_and_device_share_one_winner() {
    let (_dir, files, row, mut request) = fixture("Which day?");
    request.choice = None;
    request.text = Some("Tuesday".into());
    std::thread::scope(|scope| {
        let device = scope.spawn(|| files.submit(&request, "Blue", true, || true));
        let panel = files.remove(&row, Some("Wednesday"));
        assert_ne!(panel.is_ok(), device.join().unwrap().is_ok());
    });
    assert_eq!(files.records().unwrap().len(), 1);
}

#[test]
fn waking_does_not_send_an_answer() {
    let (_dir, files, _, mut request) = fixture("Not asked again yet: Ship?");
    request.request_id = None;
    request.choice = None;
    files.submit(&request, "Blue", true, || true).unwrap();
    assert_eq!(files.records().unwrap().len(), 0);
    request.request_id = Some("b".repeat(32));
    request.text = Some("Yes".into());
    files.submit(&request, "Blue", true, || true).unwrap();
}

#[test]
fn state_contention_releases_the_queue_without_a_write() {
    let (_dir, files, _, request) = fixture("Ship? [1: Yes]");
    let guard = super::super::state_lock(&files.state).unwrap();
    assert_eq!(files.submit(&request, "Blue", true, || true), Err(Busy));
    assert_eq!(files.records().unwrap().len(), 0);
    let _inherited = guard.try_clone().unwrap();
    guard.unlock().unwrap();
    files.submit(&request, "Blue", true, || true).unwrap();
}

#[test]
fn an_expired_session_cannot_publish_an_answer() {
    let (_dir, files, _, request) = fixture("Ship? [1: Yes]");
    assert_eq!(files.submit(&request, "Blue", true, || false), Err(Denied));
    assert_eq!(files.records().unwrap().len(), 0);
}
