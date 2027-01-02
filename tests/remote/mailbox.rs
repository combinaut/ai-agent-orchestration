use super::Home;
use rusqlite::Connection;

const ID: &str = "aa887766-1111-4000-8000-111111111111";

#[test]
fn take_unknown_is_quiet() {
    let result = Home::new().run(&["take", ID]);
    assert_eq!(result.code, Some(1));
    assert_eq!(result.text.trim(), "No new message with this id.");
}

#[test]
fn take_migrates_events_and_delivers_only_once() {
    let home = Home::new();
    let file = home.state("log.db");
    let db = Connection::open(&file).unwrap();
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    db.execute_batch(
        "CREATE TABLE events(id INTEGER PRIMARY KEY,time INTEGER,event TEXT,device TEXT) STRICT;
 INSERT INTO events VALUES(1,1,'started',NULL); PRAGMA user_version=1;",
    )
    .unwrap();
    let take = || home.run(&["take", ID]);
    assert_eq!(take().code, Some(1));
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    db.execute("INSERT INTO messages(id,device,role,text,state,wakes,made,changed) VALUES(?1,?1,7,'green','waiting',0,unixepoch(),unixepoch())",[ID]).unwrap();
    let pair = std::thread::scope(|s| {
        let other = s.spawn(take);
        [take(), other.join().unwrap()]
    });
    assert_eq!(
        pair.iter()
            .filter(|o| o.code == Some(0) && o.text == "From the owner's phone:\ngreen\n")
            .count(),
        1
    );
    assert_eq!(take().code, Some(1));
    let events = super::events(&file);
    assert_eq!(events[0], "started");
    assert_eq!(events.len(), 2);
    assert!(events[1].contains("message read") && !events[1].contains("green"));
}

#[test]
fn session_start_leaves_no_remote_peer() {
    use std::fs;
    let home = tempfile::tempdir().unwrap();
    let sessions = home.path().join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    let pid = std::process::id();
    let socket = format!("/tmp/cc-socks/{pid}.sock");
    let record = serde_json::json!({"sessionId":ID,"messagingSocketPath":socket,"startedAt":10});
    fs::write(sessions.join(format!("{pid}.json")), record.to_string()).unwrap();
    run_hook(home.path(), &socket);
    let remote = home.path().join(".orch/state/remote");
    assert!(!remote.join("peers").exists());
}

fn run_hook(home: &std::path::Path, socket: &str) {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut hook = Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("claude-event")
        .env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("HERDR_PANE_ID", "p1")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("HERDR_SOCKET_PATH", home.join("fake.sock"))
        .env("CLAUDE_CODE_MESSAGING_SOCKET", socket)
        .env("CLAUDE_CODE_MESSAGING_TOKEN", "fake")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let start =
        serde_json::json!({"session_id":ID,"hook_event_name":"SessionStart","source":"startup"});
    hook.stdin
        .take()
        .unwrap()
        .write_all(start.to_string().as_bytes())
        .unwrap();
    assert!(hook.wait().unwrap().success());
}

#[test]
fn take_uses_the_running_tool_when_session_ids_are_inherited() {
    for (owner, pid) in [("codex", 0), ("claude", std::process::id())] {
        let home = Home::new();
        assert_eq!(home.run(&["take", ID]).code, Some(1));
        let db = Connection::open(home.state("log.db")).unwrap();
        db.execute(
            "INSERT INTO messages(id,device,role,text,state,wakes,made,changed,session)
             VALUES(?1,?1,7,'green','waiting',1,unixepoch(),unixepoch(),?2)",
            [ID, owner],
        )
        .unwrap();
        let result = home
            .orch(&["take", ID])
            .env("CLAUDE_CODE_SESSION_ID", "claude")
            .env("CLAUDE_PID", pid.to_string())
            .env("CODEX_THREAD_ID", "codex")
            .capture()
            .unwrap();
        assert!(result.success(), "{owner}");
        assert_eq!(result.stdout_str(), "From the owner's phone:\ngreen\n");
    }
}

#[test]
fn lock_out_cancels_waiting_text_across_processes_with_a_locked_log() {
    let home = Home::with_a_phone();
    let db = waiting_message(&home);
    db.execute_batch("BEGIN EXCLUSIVE").unwrap();
    assert_eq!(home.run(&["lock-out", "Phone 1"]).code, Some(0));
    drop(db);
    assert!(home.state("signed-out.json").is_file());
    let _server = home.start("Open http");
    assert_eq!(
        home.run(&["take", ID]).text.trim(),
        "No new message with this id."
    );
    assert!(!home.state("signed-out.json").exists());
}

#[test]
fn interrupted_lock_out_prevents_pickup_when_both_writes_fail() {
    const OTHER: &str = "bb887766-1111-4000-8000-111111111111";
    let home = Home::with_a_phone();
    let db = waiting_message(&home);
    db.execute(
        "INSERT INTO messages(id,device,role,text,state,wakes,made,changed)
         VALUES(?1,?2,7,'blue','waiting',0,unixepoch(),unixepoch())",
        (OTHER, ID),
    )
    .unwrap();
    std::fs::create_dir(home.state("signed-out.json.tmp")).unwrap();
    db.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let locked = home.run(&["lock-out", "Phone 1"]);
    assert_eq!(locked.code, Some(0), "{}", locked.text);
    assert!(locked.text.contains("pending"));
    let mut next: serde_json::Value = serde_json::from_str(super::DEVICES).unwrap();
    next["devices"][0]["id"] = ID.into();
    std::fs::write(home.state("devices.json"), next.to_string()).unwrap();
    assert_eq!(home.run(&["lock-out", "Phone 1"]).code, Some(1));
    drop(db);
    assert_eq!(
        home.run(&["take", ID]).text.trim(),
        "No new message with this id."
    );
    assert_eq!(
        home.run(&["take", OTHER]).text,
        "From the owner's phone:\nblue\n"
    );
    assert!(home.state("lock-out.json").exists());
}

fn waiting_message(home: &Home) -> Connection {
    assert_eq!(home.run(&["take", ID]).code, Some(1));
    let db = Connection::open(home.state("log.db")).unwrap();
    let phones: serde_json::Value = serde_json::from_str(super::DEVICES).unwrap();
    let device = phones["devices"][0]["id"].as_str().unwrap();
    db.execute(
        "INSERT INTO messages(id,device,role,text,state,wakes,made,changed)
         VALUES(?1,?2,7,'green','waiting',0,unixepoch(),unixepoch())",
        (ID, device),
    )
    .unwrap();
    db
}
