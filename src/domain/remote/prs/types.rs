#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum PrState {
    ChecksFailing,
    ChangesRequested,
    UnresolvedThreads,
    ApprovedOldHead,
    Approved,
    InReview,
}

#[derive(serde::Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct PrGate {
    pub review: bool,
    pub defense: bool,
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum PrsStatus {
    Live,
    Stale { last_ok_utc: u64 },
    Unavailable { since_utc: u64 },
    Unconfigured,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct PrItem {
    pub id: String,
    pub repo: String,
    pub number: u64,
    pub url: String,
    pub title: String,
    pub owner: String,
    pub base: String,
    pub head_short: String,
    #[serde(skip)]
    pub head: String,
    pub state: PrState,
    pub failures: Vec<String>,
    pub gate: PrGate,
}

#[derive(Clone, Debug)]
pub(crate) struct RawPr {
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub head: String,
    pub base: String,
    pub owner: Option<String>,
    pub kinds: Vec<String>,
    pub failures: Vec<String>,
    pub gate: PrGate,
}
