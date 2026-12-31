mod lookup;
mod names;
pub(crate) use names::{Names, Owners};
mod project;
mod redact;
use redact::redact_label;
mod types;

use crate::domain::agents::{Groups, Snapshot};
use std::collections::{HashMap, HashSet};
pub(crate) use types::{AgentState, AiFamily, Role};

pub(crate) const MAX_AGENTS: usize = 128;
pub(crate) const MAX_NAME: usize = 64;
pub(crate) const MAX_MODEL: usize = 48;
pub(crate) const MAX_FAMILY: usize = 24;
pub(crate) const ORPHAN_BAND: u8 = 14;

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", content = "data")]
pub(crate) enum SourceStatus {
    Live,
    Stale { last_ok_utc: u64 },
    Unavailable { since_utc: u64 },
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct AgentRow {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub owner_name: Option<String>,
    pub state: AgentState,
    pub family: AiFamily,
    pub model: Option<String>,
    pub band: u8,
}

impl AgentRow {
    pub(crate) fn model_text(&self) -> &str {
        self.model.as_deref().unwrap_or("Model unknown")
    }

    pub(crate) fn role_text(&self) -> String {
        match (self.role, self.owner_name.as_deref()) {
            (Role::Coordinator, _) => "Coordinator".into(),
            (Role::Architect, _) => "Architect".into(),
            (Role::Worker, Some(owner)) => format!("Worker of {owner}"),
            (Role::Worker, None) => "Worker".into(),
        }
    }
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct AgentGroup {
    pub band: u8,
    pub architect: Option<AgentRow>,
    pub workers: Vec<AgentRow>,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(remote = "Self")]
pub(crate) struct AgentsSnapshot {
    pub rev: u64,
    pub captured_utc: u64,
    pub status: SourceStatus,
    pub coordinator: Option<AgentRow>,
    pub groups: Vec<AgentGroup>,
    pub others: Vec<AgentRow>,
    pub omitted: usize,
    pub order_degraded: bool,
}

impl AgentsSnapshot {
    pub(crate) fn all_rows(&self) -> impl Iterator<Item = &AgentRow> {
        self.coordinator
            .iter()
            .chain(
                self.groups
                    .iter()
                    .flat_map(|g| g.architect.iter().chain(&g.workers)),
            )
            .chain(&self.others)
    }

    pub(crate) fn working_count(&self) -> usize {
        self.all_rows()
            .filter(|row| row.state == AgentState::Working)
            .count()
    }

    pub(crate) fn total_shown(&self) -> usize {
        self.all_rows().count()
    }

    pub(crate) fn is_stale(&self) -> bool {
        !matches!(self.status, SourceStatus::Live)
    }

    pub(crate) fn same_view(&self, other: &Self) -> bool {
        self.captured_utc / 60 == other.captured_utc / 60
            && self.status == other.status
            && self.coordinator == other.coordinator
            && self.groups == other.groups
            && self.others == other.others
            && self.omitted == other.omitted
            && self.order_degraded == other.order_degraded
    }
}

pub(crate) fn clean_text(raw: &str, max_chars: usize) -> String {
    sanitize(&redact_label(raw), max_chars)
}

pub(crate) fn safe_name(raw: &str, fallback: &str, max_chars: usize) -> String {
    let label = clean_text(raw.trim(), max_chars);
    if label.is_empty() {
        return fallback.into();
    }
    label
}

fn is_hidden_control(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{FEFF}'
        )
}

pub(crate) fn sanitize(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut chars = raw
        .chars()
        .map(|c| if is_hidden_control(c) { '\u{FFFD}' } else { c });
    for ch in chars.by_ref().take(max_chars) {
        out.push(ch);
    }
    if chars.next().is_some() && max_chars > 0 {
        out.pop();
        out.push('…');
    }
    out
}

pub(crate) fn project(
    data: &Snapshot,
    groups: &Groups,
    models: &HashMap<String, String>,
    asking: &HashSet<(Option<String>, Option<String>)>,
    now_utc: u64,
    order_degraded: bool,
) -> (AgentsSnapshot, Names) {
    project::build(&project::Inputs {
        data,
        groups,
        models,
        asking,
        now_utc,
        order_degraded,
    })
}

pub(crate) fn mark_stale(prev: &AgentsSnapshot, now_utc: u64) -> AgentsSnapshot {
    let last_ok_utc = match prev.status {
        SourceStatus::Live => prev.captured_utc,
        SourceStatus::Stale { last_ok_utc } => last_ok_utc,
        SourceStatus::Unavailable { since_utc } => return unavailable(since_utc),
    };
    let mut copy = prev.clone();
    copy.captured_utc = now_utc;
    copy.status = SourceStatus::Stale { last_ok_utc };
    copy
}

pub(crate) fn unavailable(since_utc: u64) -> AgentsSnapshot {
    AgentsSnapshot {
        rev: 0,
        captured_utc: since_utc,
        status: SourceStatus::Unavailable { since_utc },
        coordinator: None,
        groups: Vec::new(),
        others: Vec::new(),
        omitted: 0,
        order_degraded: false,
    }
}

#[cfg(test)]
mod tests;
