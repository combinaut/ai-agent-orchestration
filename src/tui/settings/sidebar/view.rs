use super::{Panel, options};
use crate::tui::settings::Page;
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
    pub(in crate::tui::settings) fn items(&self, page: Page, width: u16) -> (Vec<Item>, usize) {
        let Some(edits) = &self.edits else {
            let rows = if page == Page::Order {
                vec![Item::heading("  Coordinator")]
            } else {
                vec![Item::heading(super::OFFLINE)]
            };
            return (rows, usize::MAX);
        };
        let groups = &edits.groups;
        if let Some(item) = self.colour_preview(groups)
            && let Some(rows) = self.picker_items(item)
        {
            return rows;
        }
        let mut rows = if page == Page::Order {
            self.architects(groups)
        } else {
            Vec::new()
        };
        if page == Page::Order {
            rows.push(Item::heading(""));
        }
        rows.extend(self.display_rows(groups, page, width));
        let count = self.architect_count(page) + options(page).count();
        (rows, self.index.min(count.saturating_sub(1)))
    }

    fn colour_preview(&self, groups: &Groups) -> Option<Item> {
        let color = self.preview_colour()?;
        let id = groups.order.get(self.index)?;
        let name = self.name(id);
        let line = Line::from(vec!["  ".into(), Span::raw("▆ ").fg(color), name.into()]);
        Some(Item { index: None, line })
    }

    fn name(&self, id: &str) -> String {
        self.names
            .get(id)
            .map_or(id, String::as_str)
            .replace(char::is_control, "")
    }

    fn architects(&self, groups: &Groups) -> Vec<Item> {
        let mut counts = HashMap::new();
        for owner in groups.owners.values() {
            *counts.entry(owner).or_insert(0usize) += 1;
        }
        let bands = Options::new(groups, "Text").on("bands");
        let mut rows = vec![order_row(bands, 7, None, "Coordinator".into())];
        for (i, id) in groups.order.iter().enumerate() {
            let suffix = match counts.get(id) {
                None => String::new(),
                Some(1) => "  1 worker".into(),
                Some(n) => format!("  {n} workers"),
            };
            let text = format!("{}. {}{suffix}", i + 1, self.name(id));
            rows.push(order_row(bands, groups.band(id), Some(i), text));
        }
        rows
    }

    fn display_rows(&self, groups: &Groups, page: Page, width: u16) -> Vec<Item> {
        let mut rows = Vec::new();
        for (i, row) in options(page).enumerate() {
            if matches!(row.key, "path" | "grace" | "headers") {
                rows.push(Item::heading(""));
            }
            let index = self.architect_count(page) + i;
            let value = value(&groups.options[row.key]);
            let text = display_value(row.name, &value, width);
            rows.push(Item::entry(index, text));
            if index == self.index && page != Page::Order {
                let mut line = Line::from("    ");
                line.spans.extend(preview(groups, row.key).spans);
                rows.push(Item {
                    index: Some(index),
                    line,
                });
            }
        }
        rows
    }
}

fn order_row(bands: bool, color: usize, index: Option<usize>, text: String) -> Item {
    let mut line = Line::default();
    if index.is_none() {
        line.push_span("  ");
    }
    if bands {
        line.push_span(stripe(color, "▆"));
        line.push_span(" ");
    }
    line.push_span(text);
    Item { line, index }
}

fn display_value(name: &str, value: &str, width: u16) -> String {
    if width < 50 {
        format!("{name}  {value}")
    } else {
        format!("{name:<35} {value}")
    }
}
