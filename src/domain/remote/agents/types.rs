#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum Role {
    Coordinator,
    Architect,
    Worker,
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum AgentState {
    Working,
    Waiting,
    Error,
    Done,
    Idle,
    Unknown,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum AiFamily {
    Claude,
    Codex,
    Gemini,
    Pi,
    Cursor,
    Other(String),
    Unknown,
}
