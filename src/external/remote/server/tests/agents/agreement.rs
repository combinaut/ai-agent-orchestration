use super::*;
use crate::{domain::remote::chat::opaque, paths::Paths};

const SEND: &str = "api/chat/send";
const SENT: &str = "api/chat/sent";
const SID: &str = "bb887766-1111-4000-8000-111111111111";

/// The phone test mac.test.ts plays the same file.
fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../../web/remote/test/chat/mac.fixture.json"
    ))
    .unwrap()
}

fn agent(state: AgentState) -> AgentsSnapshot {
    let mut snap = sample_snapshot("Coordinator", 0);
    let row = snap.coordinator.as_mut().unwrap();
    row.id = format!("a{:016x}", opaque("pane:p"));
    row.state = state;
    snap
}

fn seed(own: &Own, runtime: &str, session: &str, state: AgentState) {
    let home = own.path.parent().unwrap().as_os_str();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.to_owned())).unwrap();
    let raw = serde_json::from_value(json!({"workspaces":[],"panes":[],"agents":[
        {"pane_id":"p","workspace_id":"w","agent":runtime,"agent_session":{"value":session}}
    ]}))
    .unwrap();
    own.app.chat.update(&paths, &raw, &agent(state));
}

fn choose(browser: &mut Browser, lease: &str, epoch: &Value) {
    let id = agent(AgentState::Waiting).coordinator.unwrap().id;
    let body = json!({"lease":lease,"epoch":epoch,"agent":id});
    assert_eq!(status(&browser.post_to("api/chat", &body)), "204");
}

/// The real time of the Mac gives way to the one of the file.
fn same_row(mut row: Value, expected: &Value) {
    assert!(row["at_utc"].as_i64().unwrap() > 0);
    row["at_utc"] = expected["at_utc"].clone();
    assert_eq!(&row, expected);
}

/// A message whose bell has rung starts no Codex process.
fn ring(own: &Own) {
    let log = &own.app.auth.log;
    let row = log.waiting(clock::seconds()).unwrap().remove(0);
    assert!(log.claim(&row, SID, clock::seconds()).unwrap());
}

#[test]
fn the_mac_answers_the_phone_as_the_shared_file_says() {
    let source: Source = Arc::new(|_| Ok(agent(AgentState::Waiting)));
    run_agents(source, Duration::from_secs(30), |addr, own| {
        let file = fixture();
        let mut body = file["send"].clone();
        let signed_out = Browser::open(addr).post_to(SEND, &body);
        assert_eq!(status(&signed_out), file["signed_out"].to_string());

        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        let (_stream, lease) = chat::open_chat(addr, &browser);
        body["lease"] = json!(lease);

        seed(own, "codex", SID, AgentState::Waiting);
        choose(&mut browser, &lease, &body["epoch"]);
        same_row(json_body(&browser.post_to(SEND, &body)), &file["taken"]);
        ring(own);

        seed(own, "codex", SID, AgentState::Working);
        same_row(json_body(&browser.post_to(SEND, &body)), &file["working"]);
        let asked = json_body(&browser.post_to(SENT, &file["ask"]));
        same_row(asked[0].clone(), &file["working"]);
        assert_eq!(own.app.auth.log.waiting(clock::seconds()).unwrap().len(), 1);

        seed(own, "claude", "no-route", AgentState::Waiting);
        body["id"] = json!(SID);
        let refused = browser.post_to(SEND, &body);
        assert_eq!(status(&refused), file["no_route"].to_string());
    });
}
