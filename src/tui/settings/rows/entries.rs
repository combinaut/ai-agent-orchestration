use super::{super::editor::Entries, Item};
use crate::tui::widgets::picks::Choice;

pub(in crate::tui::settings) fn picks(name: &str, choices: &[Choice]) -> Vec<Item> {
    std::iter::once(Item::heading(name))
        .chain(choices.iter().enumerate().map(|(index, choice)| {
            let mut row = Item::entry(index, &choice.label);
            if let Some(color) = choice.swatch {
                let swatch = ratatui::text::Span::styled("▆ ", color);
                row.line.spans.insert(0, swatch);
                row.indent = 2;
            }
            row
        }))
        .collect()
}

pub(super) fn entries(e: &Entries) -> Vec<Item> {
    if !e.choices.is_empty() {
        return e
            .choices
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let tick = [' ', 'x'][usize::from(e.items.iter().any(|s| s == v))];
                let mut row = Item::entry(i, &format!("[{tick}] {v}"));
                row.indent = 4;
                row
            })
            .collect();
    }
    let mut rows: Vec<_> = e
        .items
        .iter()
        .enumerate()
        .map(|(i, s)| Item::entry(i, s))
        .collect();
    if let Some(field) = &e.field {
        if e.index == rows.len() {
            rows.push(Item::heading(""));
        }
        rows[e.index] = Item::entry(e.index, &format!("{field}▏"));
    }
    rows
}
