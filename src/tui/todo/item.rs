use super::{Row, Store};
use crate::domain::agents::name_format::NameFormat;
use crate::{todo::follow::printable, tui::readings::date};
use serde_json::Value;
use std::fmt::Write;

pub(super) struct Item {
    pub row: Row,
    pub label: String,
    pub later: bool,
    pub queued: bool,
}

fn label(text: &str) -> String {
    let text = printable(text);
    let Some((body, target)) = text.rsplit_once("->") else {
        return text;
    };
    let target = target.trim();
    let tag = if target.starts_with("http") {
        "PR on GitHub"
    } else {
        target.split_once("::").map_or(target, |(_, v)| v)
    };
    format!("{}  [{tag}]", body.trim_end())
}

impl Item {
    pub(super) fn wait(row: Row, later: Option<f64>, store: &Store) -> Self {
        let mut text = label(&row.text);
        if store.flagged.contains(&row.id) {
            text.insert_str(0, "reminder: ");
        }
        if let Some(t) = later {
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
            label(&row.text),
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

pub(super) fn owner(item: &Item, format: &NameFormat) -> String {
    let row = &item.row;
    let heading = crate::domain::todo::follow::visible_heading(&row.heading, &row.source);
    let wait = row.wait();
    if !heading.is_empty()
        && heading != row.source
        && heading.strip_suffix(".md") != Some(wait.owner)
    {
        return printable(heading);
    }
    printable(
        wait.target()
            .filter(|name| agent_name(name, format))
            .unwrap_or(wait.owner),
    )
}

fn agent_name(name: &str, format: &NameFormat) -> bool {
    use crate::domain::agents::{architect::Names, start::valid_name};
    name == "Coordinator"
        || valid_name(name)
        || format
            .identify(name)
            .is_some_and(|area| Names::new(&area, format.clone()).is_ok())
}
