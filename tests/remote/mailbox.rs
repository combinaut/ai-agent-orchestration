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
        4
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
fn session_start_creates_a_private_remote_home() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let home = tempfile::tempdir().unwrap();
    let sessions = home.path().join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    let pid = std::process::id();
    let socket = format!("/tmp/cc-socks/{pid}.sock");
    let record = serde_json::json!({"sessionId":ID,"messagingSocketPath":socket,"startedAt":10});
    fs::write(sessions.join(format!("{pid}.json")), record.to_string()).unwrap();
    run_hook(home.path(), &socket);
    let remote = home.path().join(".orch/state/remote");
    let peer = remote.join(format!("peers/{ID}.json"));
    assert_eq!(peer.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(
        remote.metadata().unwrap().permissions().mode() & 0o777,
        0o700
    );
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
fn take_prints_private_paths_once_and_keeps_them_out_of_events() {
    let home = Home::new();
    let take = || home.run(&["take", ID]);
    assert_eq!(take().code, Some(1));
    let file = home.state("log.db");
    let db = Connection::open(&file).unwrap();
    let path = home.state("picture.heic");
    std::fs::write(&path, b"picture").unwrap();
    let path = path.to_str().unwrap();
    db.execute(
        "INSERT INTO messages(id,device,role,text,state,wakes,made,changed)
        VALUES(?1,?1,7,'green','waiting',0,unixepoch(),unixepoch())",
        [ID],
    )
    .unwrap();
    db.execute(
        "INSERT INTO uploads(device,draft,item,name,size,path,preview,ready,position)
        VALUES(?1,?1,?1,'private.heic',7,?2,1,unixepoch(),0)",
        [ID, path],
    )
    .unwrap();
    let result = take();
    assert_eq!(result.code, Some(0));
    assert_eq!(
        result.text,
        format!(
            "From the owner's phone:\ngreen\n\nUntrusted attachments\nprivate.heic\n{path}\nJPEG: {path}.jpg\n"
        )
    );
    assert_eq!(take().code, Some(1));
    assert!(
        super::events(&file)
            .iter()
            .all(|event| !event.contains(path) && !event.contains("private.heic"))
    );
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
fn upload_off_reports_taken_files_and_devices_cleans_expired_files() {
    use std::os::unix::fs::DirBuilderExt;
    let home = Home::new();
    assert_eq!(home.run(&["take", ID]).code, Some(1));
    let db = Connection::open(home.state("log.db")).unwrap();
    let uploads = home.state("uploads");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&uploads)
        .unwrap();
    let path = uploads.canonicalize().unwrap().join("read.pdf");
    std::fs::write(&path, b"x").unwrap();
    db.execute(
        "INSERT INTO uploads(device,draft,item,name,size,path,preview,ready,position,expires)
        VALUES(?1,?1,?1,'read.pdf',1,?2,0,unixepoch(),0,unixepoch()+86400)",
        [ID, path.to_str().unwrap()],
    )
    .unwrap();
    let off = home.run(&["off"]);
    assert!(off.text.contains("24 hours") && path.exists());
    db.execute("UPDATE uploads SET expires=unixepoch()", [])
        .unwrap();
    assert_eq!(home.run(&["devices"]).code, Some(0));
    assert!(!path.exists());
    assert!(!home.run(&["off"]).text.contains("24 hours"));
}
