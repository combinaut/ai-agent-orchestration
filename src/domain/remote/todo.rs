pub(crate) mod answer;
mod project;
mod types;

use crate::domain::{agents::name_format::NameFormat, todo::follow::Row};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
pub(crate) use types::{StuckInput, StuckReason, TodoItem, TodoKind, TodoStatus};

pub(crate) const MAX_TODO_ITEMS: usize = 64;
pub(crate) const MAX_OWNER: usize = 64;
pub(crate) const MAX_TITLE: usize = 160;
pub(crate) const MAX_TEXT: usize = 2000;
/// All texts of one list together, as sent JSON.
pub(crate) const MAX_TEXT_BYTES: usize = 64_000;
pub(crate) const MAX_CHOICE: usize = 96;
pub(crate) const MAX_CHOICES: usize = 9;
pub(crate) const MAX_AGE: usize = 16;

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(remote = "Self")]
pub(crate) struct TodoSnapshot {
    pub rev: u64,
    pub captured_utc: u64,
    pub status: TodoStatus,
    pub failures: Vec<(&'static str, u64)>,
    pub merges: Vec<TodoItem>,
    pub questions: Vec<TodoItem>,
    pub stuck: Vec<TodoItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub later: Option<Vec<TodoItem>>,
    pub snoozed: usize,
    pub omitted: usize,
}

pub(crate) struct TodoInputs<'a> {
    pub open_rows: &'a [Row],
    pub due_ids: &'a HashSet<String>,
    pub snoozed: usize,
    pub queued_item_ids: &'a HashSet<String>,
    pub stuck: &'a [StuckInput],
    pub format: Option<&'a NameFormat>,
    pub now_utc: u64,
}

use super::agents::{clean_text, safe_name};

pub(crate) fn wait_key(row: &Row) -> String {
    let generation = row.generation.as_ref().and_then(serde_json::Number::as_f64);
    format!("{}\0{generation:?}", row.id)
}

pub(crate) fn stable_id(prefix: &str, key: &str) -> String {
    let digest = hex::encode(Sha256::digest(key.as_bytes()));
    format!("{prefix}-{}", &digest[..16])
}

pub(crate) fn project(inputs: &TodoInputs<'_>) -> TodoSnapshot {
    project::build(inputs)
}

#[cfg(test)]
pub(crate) fn empty(now_utc: u64) -> TodoSnapshot {
    TodoSnapshot {
        status: TodoStatus::Live,
        ..unavailable(now_utc)
    }
}

pub(crate) fn unavailable(since_utc: u64) -> TodoSnapshot {
    TodoSnapshot {
        rev: 0,
        captured_utc: since_utc,
        status: TodoStatus::Unavailable { since_utc },
        failures: vec![],
        merges: Vec::new(),
        questions: Vec::new(),
        stuck: Vec::new(),
        later: None,
        snoozed: 0,
        omitted: 0,
    }
}

pub(crate) fn mark_stale(prev: &TodoSnapshot, now_utc: u64) -> TodoSnapshot {
    let last_ok_utc = match prev.status {
        TodoStatus::Live => prev.captured_utc,
        TodoStatus::Stale { last_ok_utc } => last_ok_utc,
        TodoStatus::Unavailable { since_utc } => return unavailable(since_utc),
    };
    let mut copy = prev.clone();
    copy.captured_utc = now_utc;
    copy.status = TodoStatus::Stale { last_ok_utc };
    copy
}

fn sent_bytes(text: &String) -> usize {
    serde_json::to_string(text).map_or(usize::MAX, |json| json.len())
}

impl TodoSnapshot {
    pub(crate) fn defer(&mut self, rows: &[Row], inputs: &TodoInputs<'_>) {
        let room = MAX_TODO_ITEMS.saturating_sub(self.shown_count());
        self.omitted += rows.len().saturating_sub(room);
        self.later = Some(
            rows.iter()
                .take(room)
                .map(|r| project::project_wait(r, inputs))
                .collect(),
        );
        self.share_texts();
    }

    pub(crate) fn shown_count(&self) -> usize {
        self.merges.len()
            + self.questions.len()
            + self.stuck.len()
            + self.later.as_ref().map_or(0, Vec::len)
    }

    /// Gives the texts of the list, in its order, what is left of `MAX_TEXT_BYTES`.
    pub(crate) fn share_texts(&mut self) {
        let mut left = MAX_TEXT_BYTES;
        let lists = [&mut self.merges, &mut self.questions, &mut self.stuck];
        for item in lists
            .into_iter()
            .flatten()
            .chain(self.later.iter_mut().flatten())
        {
            let bytes = item.text.as_ref().map_or(0, sent_bytes);
            if bytes > left {
                item.text = None;
                item.answer = None;
                item.text_on_mac = true;
            } else {
                left -= bytes;
            }
        }
    }

    pub(crate) fn same_view(&self, other: &Self) -> bool {
        self.captured_utc / 60 == other.captured_utc / 60
            && self.status == other.status
            && self.failures == other.failures
            && self.merges == other.merges
            && self.questions == other.questions
            && self.later == other.later
            && self.stuck == other.stuck
            && self.snoozed == other.snoozed
            && self.omitted == other.omitted
    }
}

#[cfg(test)]
mod tests;
