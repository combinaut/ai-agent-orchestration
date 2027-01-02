mod clean;
mod records;
pub(crate) mod sent;
pub(crate) use records::Record;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct ChatSelection {
    pub lease: String,
    pub epoch: u32,
    pub agent: Option<String>,
    #[cfg_attr(test, ts(optional))]
    pub seat: Option<String>,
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
    pub row: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub can_send: Option<bool>,
    pub page: ChatPage,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ChatPage {
    /// Empty while the log is not read.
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
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub files: Option<Vec<sent::SentFile>>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) enum ChatKind {
    Owner,
    Event,
    Agent,
    Unknown,
    Command,
    Output,
    Files,
    Diff,
    Question,
    Gap,
    Handover,
}

#[test]
fn conversation_fixture_fits_one_frame() {
    let json = include_str!("../../../web/remote/src/agents/chat.fixture.json");
    let event: ChatEvent = serde_json::from_str(json).unwrap();
    assert_eq!(event.can_send, None);
    assert_eq!(event.row.as_ref(), Some(&event.agent));
    assert!(serde_json::to_vec(&event).unwrap().len() < 32 * 1024 - 32);
    let mut ids = std::collections::HashSet::new();
    assert!(event.page.items.iter().all(|item| ids.insert(&item.id)));
}

mod binding;
pub(crate) use binding::{Binding, Runtime, ambiguous, role_key, roster};

pub(crate) fn opaque(value: &str) -> u64 {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(value.as_bytes());
    u64::from_be_bytes(digest[..8].try_into().unwrap_or_default())
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Action {
    Open,
    End,
    Handover,
    Denied,
}
