#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum BarLevel {
    Normal,
    Warn,
    Over,
}

impl BarLevel {
    pub(crate) const fn class(self) -> &'static str {
        match self {
            Self::Normal => "bar",
            Self::Warn => "bar warn",
            Self::Over => "bar over",
        }
    }
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct LimitBar {
    pub pct: u8,
    pub level: BarLevel,
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum MachineStatus {
    Live,
    Stale { last_ok_utc: u64 },
    Unavailable { since_utc: u64 },
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct UsageRow {
    pub id: String,
    pub provider: String,
    pub window_label: String,
    pub value_text: String,
    pub pace_text: String,
    pub reset_utc: Option<u64>,
    pub avoided_until_utc: Option<u64>,
    pub bar: Option<LimitBar>,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostMetric {
    pub id: String,
    pub label: String,
    pub value_text: String,
    pub detail_text: String,
    pub bar: Option<LimitBar>,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum WatcherHealth {
    Fresh,
    Unavailable,
    Disabled,
    Stale(Vec<String>),
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(remote = "Self")]
pub(crate) struct MachineSnapshot {
    pub rev: u64,
    pub captured_utc: u64,
    pub status: MachineStatus,
    pub failures: Vec<(&'static str, u64)>,
    pub usage: Vec<UsageRow>,
    pub host: Vec<HostMetric>,
    pub active_slots: Vec<String>,
    pub omitted: usize,
    pub slots_omitted: usize,
    pub watchers: WatcherHealth,
}
