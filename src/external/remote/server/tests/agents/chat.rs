#[cfg(target_os = "macos")]
mod shown;
use super::*;
use crate::{domain::remote::chat::opaque, paths::Paths};
use std::{fs, io::Write};

fn seed(own: &Own, sid: &str, word: &str) -> std::path::PathBuf {
    let home = own
        .path
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .canonicalize()
        .unwrap();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.clone().into_os_string())).unwrap();
    let dir = paths.claude.root().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{sid}.jsonl"));
    let mut log = fs::File::create(&file).unwrap();
    for i in 0..150 {
        let row = json!({"type":"assistant","sessionId":sid,"message":{"content":[{"type":"text","text":format!("{word}-{i}")}]}});
        writeln!(log, "{row}").unwrap();
    }
    let pane = if sid == "two" { "successor" } else { "p" };
    let mut snap = sample();
    snap.coordinator.as_mut().unwrap().id = format!("a{:016x}", opaque(&format!("pane:{pane}")));
    let raw = serde_json::from_value(json!({"workspaces":[],"panes":[],"agents":[
        {"pane_id":pane,"workspace_id":"w","agent":"claude","agent_session":{"value":sid}}
    ]}))
    .unwrap();
    own.app.chat.update(&paths, &raw, &snap);
    file
}

fn sample() -> AgentsSnapshot {
    let mut snap = sample_snapshot("Coordinator", 0);
    snap.coordinator.as_mut().unwrap().id = format!("a{:016x}", opaque("pane:p"));
    snap
}

fn frame(stream: &mut Client, expected: &str) -> Value {
    let data = read_while(stream, |data| {
        !data.contains(expected)
            || !data
                .rsplit_once("event: chat\ndata: ")
                .is_some_and(|(_, s)| s.contains("}\n\n"))
    });
    let frame = data.rsplit_once("event: chat\ndata: ").unwrap().1;
    serde_json::from_str(frame.lines().next().unwrap()).unwrap()
}

#[test]
fn only_a_live_lease_can_select_an_agent() {
    let source: Source = Arc::new(|_| Ok(sample()));
    run_agents(source, Duration::from_secs(30), |addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        let mut body =
            json!({"lease":"expired","epoch":1,"agent":sample().coordinator.unwrap().id});
        assert_eq!(status(&browser.post_to("api/chat", &body)), "409");
        let (mut stream, lease) = open_chat(addr, &browser);
        body["lease"] = lease.into();
        seed(own, "one", "harbour");
        let token = std::mem::replace(&mut browser.token, "invalid".into());
        assert_eq!(status(&browser.post_to("api/chat", &body)), "410");
        browser.token = token;
        assert_eq!(status(&browser.post_to("api/chat", &body)), "204");
        assert_eq!(status(&browser.post_to("api/chat", &body)), "409");
        check_history(&mut browser, &mut stream, &body);
        check_handover(own, &mut stream, &body);
        let safety = browser.get("api/safety");
        assert!(safety.contains("watch handover"));
        assert!(!safety.contains("island"));
        body["epoch"] = 2.into();
        body["agent"] = Value::Null;
        assert_eq!(status(&browser.post_to("api/chat", &body)), "204");
    });
}

fn check_handover(own: &Own, stream: &mut Client, body: &Value) {
    seed(own, "two", "island");
    let next = frame(stream, "island-149");
    assert_eq!(next["agent"], body["agent"]);
    assert_eq!(next["row"], format!("a{:016x}", opaque("pane:successor")));
    assert_eq!(next["page"]["items"][0]["kind"], "Handover");
    assert!(!next.to_string().contains("harbour"));
}

fn open_chat(addr: SocketAddr, browser: &Browser) -> (Client, String) {
    let mut stream = open_stream(addr, &browser.cookie);
    let first = read_frame(&mut stream, "chat-lease");
    assert!(first.contains("event: machine\n"));
    assert!(!first.contains("event: chat\n"));
    let lease = first
        .split_once("event: chat-lease\ndata: ")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap();
    (stream, lease.into())
}

fn check_history(browser: &mut Browser, stream: &mut Client, body: &Value) {
    let latest = frame(stream, "harbour-149");
    assert_eq!(latest["can_send"], false);
    assert_eq!(latest["row"], body["agent"]);
    let mut earlier = json!({"lease":body["lease"],"epoch":9,"before":latest["page"]["before"]});
    assert_eq!(
        status(&browser.post_to("api/chat/earlier", &earlier)),
        "409"
    );
    earlier["epoch"] = 1.into();
    let response = browser.post_to("api/chat/earlier", &earlier);
    assert_eq!(status(&response), "200");
    assert_eq!(json_body(&response)["row"], body["agent"]);
    assert_eq!(json_body(&response)["can_send"], false);
    assert_eq!(
        json_body(&response)["page"]["items"][0]["text"],
        "harbour-0"
    );
}

#[test]
fn audit_failure_refuses_a_watch() {
    let source: Source = Arc::new(|_| Ok(sample()));
    run_agents(source, Duration::from_secs(30), |addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        let (stream, lease) = open_chat(addr, &browser);
        seed(own, "one", "private");
        let db = rusqlite::Connection::open(own.path.with_file_name("log.db")).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        let body = json!({"lease":lease,"epoch":1,"agent":sample().coordinator.unwrap().id});
        assert_eq!(status(&browser.post_to("api/chat", &body)), "503");
        db.execute_batch("ROLLBACK").unwrap();
        drop(stream);
    });
}

#[test]
fn mailbox_declines_a_session_without_a_route() {
    let source: Source = Arc::new(|_| Ok(sample()));
    run_agents(source, Duration::from_secs(30), |addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        let (_stream, lease) = open_chat(addr, &browser);
        seed(own, "one", "harbour");
        let select = json!({"lease":lease,"epoch":1,"agent":sample().coordinator.unwrap().id});
        assert_eq!(status(&browser.post_to("api/chat", &select)), "204");
        let mut body = json!({"lease":lease,"epoch":2,"id":"aa887766-1111-4000-8000-111111111111","text":"green","again":false});
        assert_eq!(status(&browser.post_to("api/chat/send", &body)), "409");
        body["epoch"] = json!(1);
        assert_eq!(status(&browser.post_to("api/chat/send", &body)), "424");
        assert!(
            own.app
                .auth
                .log
                .waiting(clock::seconds())
                .unwrap()
                .is_empty()
        );
    });
}
