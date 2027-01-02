#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum TodoStatus {
    Live,
    Stale { last_ok_utc: u64 },
    Unavailable { since_utc: u64 },
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum StuckReason {
    Waiting,
    Blocked,
    Error,
    ArchitectIdle,
    Unreadable,
}

pub(super) fn age(minutes: u64) -> String {
    crate::domain::todo::age(
        std::time::Duration::from_secs(minutes.saturating_mul(60)).as_secs_f64(),
    )
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum TodoKind {
    Merge {
        pr_url: String,
        pr_label: String,
    },
    Question {
        choices: Vec<String>,
        in_pane: bool,
        queued: bool,
    },
    Stuck {
        reason: StuckReason,
        minutes: Option<u64>,
    },
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct TodoItem {
    pub id: String,
    pub owner: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub text: Option<String>,
    /// The text is longer than the title and only on the Mac.
    pub text_on_mac: bool,
    pub age: Option<String>,
    pub reminder_due: bool,
    pub kind: TodoKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub answer: Option<super::answer::TodoAnswer>,
}

#[derive(Clone)]
pub(crate) struct StuckInput {
    pub key: String,
    pub name: String,
    pub owner: String,
    pub reason: StuckReason,
    pub minutes: Option<u64>,
}
