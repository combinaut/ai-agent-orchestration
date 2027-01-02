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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(test, ts(as = "Option<Vec<String>>", optional))]
    pub files: Vec<String>,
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

#[derive(Serialize, Debug)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ChatMissing {
    pub missing: Vec<String>,
}

pub(crate) const MIB: u64 = 1024 * 1024;

pub(crate) fn allowance(
    files: u64,
    used: u64,
    reserved: u64,
    free: u64,
    preview: bool,
) -> Option<bool> {
    let fits = |extra| {
        files + 1 + extra <= 128
            && used + reserved + extra * 2 * MIB <= 4096 * MIB
            && free >= 2048 * MIB + reserved + extra * 2 * MIB
    };
    fits(0).then(|| preview && fits(1))
}

pub(crate) fn extension(name: &str) -> Option<&str> {
    let (_, ext) = name.rsplit_once('.')?;
    ((1..128).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(ext)
}

pub(crate) fn previewable(ext: &str) -> bool {
    matches!(
        ext,
        "heic" | "heif" | "png" | "jpg" | "jpeg" | "webp" | "gif" | "pdf"
    )
}

pub(crate) fn suffix(name: &str) -> String {
    extension(name).unwrap_or("bin").to_ascii_lowercase()
}

impl ChatSend {
    pub(crate) fn valid(&self) -> bool {
        valid_id(&self.id)
            && self.text.trim().len() <= 4096
            && (!self.text.trim().is_empty() || !self.files.is_empty())
            && self.files.len() <= 4
            && self
                .files
                .iter()
                .enumerate()
                .all(|(i, id)| valid_id(id) && !self.files[..i].contains(id))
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
