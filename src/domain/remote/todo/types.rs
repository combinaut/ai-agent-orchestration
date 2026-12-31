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

impl StuckReason {
    pub(crate) fn label(self, minutes: Option<u64>) -> String {
        match (self, minutes) {
            (Self::Waiting, Some(m)) => format!("Waiting {}", age(m)),
            (Self::Waiting, None) => "Waiting".into(),
            (Self::Blocked, _) => "Blocked".into(),
            (Self::Error, _) => "Error".into(),
            (Self::ArchitectIdle, Some(m)) => format!("Idle {}", age(m)),
            (Self::ArchitectIdle, None) => "Idle".into(),
            (Self::Unreadable, _) => "Status unreadable".into(),
        }
    }

    pub(crate) fn dot_class(self) -> &'static str {
        match self {
            Self::Error => "d",
            Self::Waiting | Self::Blocked | Self::ArchitectIdle | Self::Unreadable => "o",
        }
    }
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

impl TodoKind {
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Merge { .. } => "Merge to approve",
            Self::Question { .. } => "Question",
            Self::Stuck { .. } => "Stuck agent",
        }
    }

    pub(crate) fn band(&self) -> &'static str {
        match self {
            Self::Merge { .. } => "b3",
            Self::Question { .. } => "b0",
            Self::Stuck { .. } => "b15",
        }
    }
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct TodoItem {
    pub id: String,
    pub owner: String,
    pub title: String,
    pub age: Option<String>,
    pub reminder_due: bool,
    pub kind: TodoKind,
}

#[derive(Clone)]
pub(crate) struct StuckInput {
    pub key: String,
    pub name: String,
    pub owner: String,
    pub reason: StuckReason,
    pub minutes: Option<u64>,
}
