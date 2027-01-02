use super::{Row, Store};
use crate::domain::{agents::name_format::NameFormat, todo::item};
use crate::{todo::follow::printable, tui::readings::date};
use serde_json::Value;
use std::fmt::Write;

pub(super) struct Item {
    pub row: Row,
    pub label: String,
    pub later: bool,
    pub queued: bool,
}

impl Item {
    pub(super) fn wait(row: Row, later: Option<f64>, store: &Store) -> Self {
        let mut text = item::label(&row.text);
        if store.flagged.contains(&row.id) {
            text.insert_str(0, "reminder: ");
        }
        if later == Some(f64::MAX) {
            text.push_str("  (for later)");
        } else if let Some(t) = later {
            let _ = write!(text, "  (back at {})", date(t, "%H:%M"));
        }
        Self {
            row,
            label: text,
            later: later.is_some(),
            queued: false,
        }
    }
    pub(super) fn queued(data: &Value) -> Option<Self> {
        let row = Row {
            id: data["id"].as_str()?.into(),
            source: data["architect"].as_str()?.into(),
            heading: data["heading"].as_str().unwrap_or_default().into(),
            text: data["text"].as_str()?.into(),
            display: String::new(),
            generation: None,
            paused: false,
        };
        let stamp = date(data["at"].as_f64()?, "%H:%M");
        let reason = printable(data["failure"].as_str().unwrap_or_default());
        let reason = if reason.is_empty() {
            reason
        } else {
            format!(": {reason}")
        };
        let label = format!(
            "{}  → answer: {}  (not delivered yet, queued {stamp}{reason})",
            item::label(&row.text),
            printable(data["answer"].as_str()?)
        );
        Some(Self {
            row,
            label,
            later: false,
            queued: true,
        })
    }
}

pub(super) fn owner(entry: &Item, format: &NameFormat) -> String {
    item::owner(&entry.row, format)
}
