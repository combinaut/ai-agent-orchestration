use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct ChatSelection {
    pub lease: String,
    pub epoch: u32,
    pub agent: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct ChatEarlier {
    pub lease: String,
    pub epoch: u32,
    pub before: String,
}

#[derive(Serialize, Deserialize, Debug)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ChatEvent {
    pub lease: String,
    pub epoch: u32,
    pub agent: String,
    pub page: ChatPage,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ChatPage {
    pub generation: String,
    pub items: Vec<ChatItem>,
    pub before: Option<String>,
    pub status: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ChatItem {
    pub id: String,
    pub kind: ChatKind,
    pub text: String,
    pub call: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) enum ChatKind {
    Owner,
    Agent,
    Unknown,
    Command,
    Output,
    Diff,
    Question,
    Gap,
    Handover,
}

#[test]
fn conversation_fixture_fits_one_frame() {
    let json = include_str!("../../../web/remote/src/agents/chat.fixture.json");
    let event: ChatEvent = serde_json::from_str(json).unwrap();
    assert!(serde_json::to_vec(&event).unwrap().len() < 32 * 1024 - 32);
    let mut ids = std::collections::HashSet::new();
    assert!(event.page.items.iter().all(|item| ids.insert(&item.id)));
}
