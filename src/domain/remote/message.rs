use serde::{Deserialize, Serialize};
use uuid::{Uuid, Variant, Version};

#[derive(Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct ChatSend {
    pub lease: String,
    pub epoch: u32,
    pub id: String,
    pub text: String,
    pub again: bool,
}

#[derive(Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct ChatIds {
    pub ids: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ChatSent {
    #[serde(skip)]
    pub pending_role: Option<u64>,
    pub id: String,
    pub state: State,
    pub waits: Option<Wait>,
    pub why: Option<Why>,
    pub at_utc: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "MessageState"))]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Sent,
    Read,
    NotSent,
    Unknown,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "MessageWait"))]
#[serde(rename_all = "snake_case")]
pub(crate) enum Wait {
    Busy,
    Wake,
    Late,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "MessageWhy"))]
#[serde(rename_all = "snake_case")]
pub(crate) enum Why {
    Ended,
    SignedOut,
    Expired,
}

impl ChatSent {
    pub(crate) fn activity(mut self, working: impl FnOnce(u64) -> bool) -> Self {
        if self.waits != Some(Wait::Late) && self.pending_role.is_some_and(working) {
            self.waits = Some(Wait::Busy);
        }
        self
    }
}

pub(crate) fn valid_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok_and(|u| {
        u.get_version() == Some(Version::Random)
            && u.get_variant() == Variant::RFC4122
            && u.to_string() == id
    })
}

impl ChatSend {
    pub(crate) fn valid(&self) -> bool {
        valid_id(&self.id)
            && (1..=4096).contains(&self.text.trim().len())
            && self
                .text
                .chars()
                .all(|c| !c.is_control() || matches!(c, '\n' | '\t'))
    }
}

pub(crate) struct Waiting {
    pub id: String,
    pub role: u64,
    pub session: Option<String>,
    pub wakes: u8,
    pub round: i64,
    pub woken: i64,
}

impl Waiting {
    pub(crate) fn due(&self, now: i64, session: &str, idle: bool) -> bool {
        if self.wakes == 0 {
            return true;
        }
        if self.wakes >= 3 || !idle {
            return false;
        }
        self.session.as_deref() != Some(session)
            || now.saturating_sub(self.woken) >= if self.wakes == 1 { 30 } else { 180 }
    }
}

#[test]
fn mailbox_wakes_only_retry_when_idle() {
    let mut row = Waiting {
        id: String::new(),
        role: 0,
        session: Some("a".into()),
        wakes: 0,
        round: 0,
        woken: 1,
    };
    for n in 0..6 {
        row.wakes = n;
        assert_eq!(row.due(400, "a", true), n < 3);
        assert_eq!(row.due(400, "a", false), n == 0);
    }
    for (n, delay) in [(1, 30), (2, 180)] {
        row.wakes = n;
        assert!(!row.due(delay, "a", true));
        assert!(row.due(delay + 1, "a", true));
        assert!(row.due(2, "b", true));
    }
}
