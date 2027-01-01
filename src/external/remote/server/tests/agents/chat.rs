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
    let raw = serde_json::from_value(json!({"workspaces":[],"panes":[],"agents":[
        {"pane_id":"p","workspace_id":"w","agent":"claude","agent_session":{"value":sid}}
    ]}))
    .unwrap();
    own.app.chat.update(&paths, &raw, &sample());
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
        let mut stream = open_stream(addr, &browser.cookie);
        let first = read_until(&mut stream, "event: chat-lease\ndata: ");
        assert!(first.contains("event: machine\n"));
        assert!(!first.contains("event: chat\n"));
        body["lease"] = first
            .split_once("event: chat-lease\ndata: ")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap()
            .into();
        seed(own, "one", "harbour");
        assert_eq!(status(&browser.post_to("api/chat", &body)), "204");
        assert_eq!(status(&browser.post_to("api/chat", &body)), "409");
        let latest = frame(&mut stream, "harbour-149");
        let earlier = json!({"lease":body["lease"],"epoch":1,"before":latest["page"]["before"]});
        let response = browser.post_to("api/chat/earlier", &earlier);
        assert_eq!(status(&response), "200");
        assert_eq!(
            json_body(&response)["page"]["items"][0]["text"],
            "harbour-0"
        );
        seed(own, "two", "island");
        let next = frame(&mut stream, "island-149");
        assert_eq!(next["page"]["items"][0]["kind"], "Handover");
        assert!(!next.to_string().contains("harbour"));
        let safety = browser.get("api/safety");
        assert!(safety.contains("watch handover"));
        assert!(!safety.contains("island"));
        body["epoch"] = 2.into();
        body["agent"] = Value::Null;
        assert_eq!(status(&browser.post_to("api/chat", &body)), "204");
    });
}
