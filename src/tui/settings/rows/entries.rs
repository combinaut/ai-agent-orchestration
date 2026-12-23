use super::{super::editor::Entries, Item};
use crate::tui::widgets::picks::Choice;

pub(super) fn picks(name: &str, choices: &[Choice], selected: usize) -> Vec<Item> {
    std::iter::once(Item::heading(name))
        .chain(choices.iter().enumerate().map(|(index, choice)| {
            let mark = if index == selected { "> " } else { "  " };
            Item::entry(index, format!("{mark}{}", choice.label))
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
                Item::entry(i, format!("  [{tick}] {v}"))
            })
            .collect();
    }
    let mut rows: Vec<_> = e
        .items
        .iter()
        .enumerate()
        .map(|(i, s)| Item::entry(i, format!("  {s}")))
        .collect();
    if let Some(field) = &e.field {
        if e.index == rows.len() {
            rows.push(Item::heading(""));
        }
        rows[e.index] = Item::entry(e.index, format!("  {field}▏"));
    }
    rows
}
