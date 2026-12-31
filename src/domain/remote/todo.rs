mod project;
mod types;

use crate::domain::{agents::name_format::NameFormat, todo::follow::Row};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
pub(crate) use types::{StuckInput, StuckReason, TodoItem, TodoKind, TodoStatus};

pub(crate) const MAX_TODO_ITEMS: usize = 64;
pub(crate) const MAX_OWNER: usize = 64;
pub(crate) const MAX_TITLE: usize = 160;
pub(crate) const MAX_CHOICE: usize = 96;
pub(crate) const MAX_CHOICES: usize = 9;
pub(crate) const MAX_AGE: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TodoSnapshot {
    pub rev: u64,
    pub captured_utc: u64,
    pub status: TodoStatus,
    pub watcher_stale_utc: Option<u64>,
    pub merges: Vec<TodoItem>,
    pub questions: Vec<TodoItem>,
    pub stuck: Vec<TodoItem>,
    pub snoozed: usize,
    pub omitted: usize,
}

pub(crate) struct TodoInputs<'a> {
    pub open_rows: &'a [Row],
    pub due_ids: &'a HashSet<String>,
    pub snoozed: usize,
    pub queued_item_ids: &'a HashSet<String>,
    pub stuck: &'a [StuckInput],
    pub format: &'a NameFormat,
    pub now_utc: u64,
    pub watcher_stale_utc: Option<u64>,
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

pub(crate) fn clean_text(raw: &str, max_chars: usize) -> String {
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

pub(crate) fn safe_name(raw: &str, fallback: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    let path_like = trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with("~/")
        || trimmed.starts_with("./")
        || trimmed.starts_with("../")
        || trimmed.contains('/')
        || trimmed.contains('\\');
    if path_like {
        return fallback.into();
    }
    let clean = clean_text(trimmed, max_chars);
    if clean.trim().is_empty() {
        fallback.into()
    } else {
        clean
    }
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
        watcher_stale_utc: None,
        merges: Vec::new(),
        questions: Vec::new(),
        stuck: Vec::new(),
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

impl TodoSnapshot {
    pub(crate) fn shown_count(&self) -> usize {
        self.merges.len() + self.questions.len() + self.stuck.len()
    }

    pub(crate) fn total_count(&self) -> usize {
        self.shown_count() + self.omitted
    }

    pub(crate) fn all_items(&self) -> impl Iterator<Item = &TodoItem> {
        self.merges.iter().chain(&self.questions).chain(&self.stuck)
    }

    pub(crate) fn is_stale(&self) -> bool {
        !matches!(self.status, TodoStatus::Live)
    }

    pub(crate) fn same_view(&self, other: &Self) -> bool {
        self.captured_utc / 60 == other.captured_utc / 60
            && self.status == other.status
            && self.watcher_stale_utc.map(|t| t / 60) == other.watcher_stale_utc.map(|t| t / 60)
            && self.merges == other.merges
            && self.questions == other.questions
            && self.stuck == other.stuck
            && self.snoozed == other.snoozed
            && self.omitted == other.omitted
    }
}

#[cfg(test)]
mod tests;
