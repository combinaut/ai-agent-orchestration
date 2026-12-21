use super::{DISPLAY, Panel};
use crate::{
    domain::agents::{Groups, Options, SWATCHES},
    tui::{
        settings::rows::Item,
        sidebar::{icons, labels},
    },
};
use ratatui::{
    style::{Color, Stylize},
    text::{Line, Span},
};
use serde_json::Value;
use std::collections::HashMap;

fn stripe(index: usize, symbol: &'static str) -> Span<'static> {
    Span::raw(symbol).fg(SWATCHES[index].1.parse::<Color>().unwrap_or_default())
}

fn value(v: &Value) -> String {
    match v {
        Value::Bool(true) => "On".into(),
        Value::Bool(false) => "Off".into(),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}

fn tab_bar(o: &Options) -> Line<'static> {
    let path = match o.choice("path") {
        "Full" => "~/Projects/shop",
        "Off" => "",
        _ => "shop",
    };
    let parts = [
        path,
        if o.on("branch") { "main" } else { "" },
        if o.on("extras") { "To-do 3" } else { "" },
    ];
    let text = parts
        .into_iter()
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    Line::from(if text.is_empty() {
        "Tab bar hidden".into()
    } else {
        text
    })
}

fn preview(groups: &Groups, key: &str) -> Line<'static> {
    let o = Options::new(groups, "Text");
    match key {
        "path" | "branch" | "extras" => tab_bar(&o),
        "fresh" | "stale" => Line::from(vec![
            format!("Fresh {} min · Idle · ", groups.options["fresh"]).into(),
            format!("Faded at {} min", groups.options["stale"]).dim(),
        ]),
        _ => {
            let mut line = Line::default();
            if o.on("bands") {
                line.push_span(stripe(0, "▎"));
                line.push_span(" · ");
            }
            let icon = icons::icon("codex", o.choice("icons"));
            if !icon.is_empty() {
                line.push_span(format!("{icon} · "));
            }
            if o.on("marks") {
                line.push_span("✓ ");
            }
            line.push_span(labels::sample(&o));
            line
        }
    }
}

impl Panel {
    pub(in crate::tui::settings) fn items(&self) -> (Vec<Item>, usize) {
        let mut rows = vec![Item::heading("Architect order (Coordinator always first)")];
        let Some(edits) = &self.edits else {
            rows.push(order_row(false, 7, None, "  Coordinator".into()));
            return (rows, usize::MAX);
        };
        let groups = &edits.groups;
        if self.display {
            return (self.display_rows(groups), self.index);
        }
        self.architects(groups, &mut rows);
        if groups.order.is_empty() {
            rows.push(Item::heading("No architects detected"));
        }
        for text in [
            "",
            "Workers always sit under their architect.",
            "A new architect joins at the bottom.",
        ] {
            rows.push(Item {
                index: None,
                line: Line::from(format!("  {text}")),
            });
        }
        (rows, self.index)
    }
    fn architects(&self, groups: &Groups, rows: &mut Vec<Item>) {
        let mut counts = HashMap::new();
        for owner in groups.owners.values() {
            *counts.entry(owner).or_insert(0usize) += 1;
        }
        let bands = Options::new(groups, "Text").on("bands");
        rows.push(order_row(bands, 7, None, "  Coordinator".into()));
        for (i, id) in groups.order.iter().enumerate() {
            let suffix = match counts.get(id) {
                None => String::new(),
                Some(1) => "  1 worker".into(),
                Some(n) => format!("  {n} workers"),
            };
            let name = self
                .names
                .get(id)
                .unwrap_or(id)
                .replace(char::is_control, "");
            let text = format!("{} {}. {name}{suffix}", self.cursor(i), i + 1);
            rows.push(order_row(bands, groups.band(id), Some(i), text));
        }
    }
    fn cursor(&self, i: usize) -> char {
        if i == self.index { '>' } else { ' ' }
    }
    fn display_rows(&self, groups: &Groups) -> Vec<Item> {
        let mut rows = vec![Item::heading("Sidebar display")];
        for (i, row) in DISPLAY.iter().enumerate() {
            let text = format!(
                "  {} {:<35} {}",
                self.cursor(i),
                row.name,
                value(&groups.options[row.key])
            );
            let item = Item::entry(i, text);
            rows.push(item);
            if i == self.index {
                let mut line = Line::from("    ");
                line.spans.extend(preview(groups, row.key).spans);
                rows.push(Item {
                    index: Some(i),
                    line,
                });
            }
        }
        rows
    }
}

fn order_row(bands: bool, color: usize, index: Option<usize>, text: String) -> Item {
    let mut line = Line::from("  ");
    if bands {
        line.push_span(stripe(color, "▆"));
        line.push_span(" ");
    }
    line.push_span(text);
    Item { line, index }
}
