use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct State {
    pub(crate) active: BTreeMap<String, String>,
    pub(crate) since: BTreeMap<String, i64>,
    pub(crate) seq: i64,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Alert {
    pub(crate) text: String,
    pub(crate) owner: Option<String>,
    pub(crate) reason: String,
}
impl Alert {
    pub(super) fn clear(text: &str) -> Self {
        Self {
            reason: "clear".into(),
            ..Self::start(text)
        }
    }
    pub(super) fn start(text: &str) -> Self {
        Self {
            text: text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(4096)
                .collect(),
            owner: None,
            reason: "start".into(),
        }
    }
    pub(crate) fn line(&self, mode: &str, at: i64) -> String {
        let stamp = jiff::Timestamp::from_second(at).unwrap_or_default();
        format!("{stamp} {mode}: {} ({})", self.text, self.reason)
    }
}
pub(super) fn changes(
    old: &State,
    active: BTreeMap<String, String>,
    _now: i64,
) -> (State, Vec<Alert>) {
    let alerts = active
        .iter()
        .filter(|(key, value)| old.active.get(*key) != Some(*value))
        .map(|(_, text)| Alert::start(text))
        .collect();
    (
        State {
            active,
            ..old.clone()
        },
        alerts,
    )
}
