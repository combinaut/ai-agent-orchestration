use serde::{Deserialize, Serialize};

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
