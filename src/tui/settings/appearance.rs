use super::{App, Tab, rows::Item};
use crate::tui::theme;
use ratatui::{
    style::Stylize,
    text::{Line, Span},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Sidebar,
    Status,
}

impl App {
    pub(super) fn appearance_open(&self) -> bool {
        self.tab == Tab::Appearance && self.query.is_none()
    }

    pub(super) fn switch_section(&mut self) {
        self.section = match self.section {
            Section::Sidebar => Section::Status,
            Section::Status => Section::Sidebar,
        };
        if self.status_open() && self.doctor.live {
            self.status_values = crate::external::statusline::Preview::probe();
        }
    }

    pub(super) fn focus_appearance_row(&mut self, index: usize) {
        let sidebar = self.sidebar.count();
        if index < sidebar {
            self.section = Section::Sidebar;
            self.sidebar.select(index);
        } else {
            self.section = Section::Status;
            self.index = index - sidebar;
        }
    }

    pub(super) fn appearance_items(&self, width: u16) -> (Vec<Item>, usize) {
        let sidebar = self.sidebar_open();
        let (items, selected) = self.sidebar.items(sidebar, width);
        if self.sidebar.picking() {
            return (items, selected);
        }
        let mut rows = section(
            "Sidebar",
            "Order of architects. Workers sit under their architect.",
            sidebar,
        );
        rows.extend(items);
        rows.push(Item::heading(""));
        rows.extend(self.status_items(!sidebar));
        let selected = if sidebar {
            selected
        } else {
            self.sidebar.count() + self.index
        };
        (rows, selected)
    }

    fn status_items(&self, active: bool) -> Vec<Item> {
        let mut rows = section(
            "Status line",
            "Blocks shown under each Claude session.",
            active,
        );
        if active {
            let start = self.sidebar.count();
            rows.extend(
                self.blocks
                    .iter()
                    .enumerate()
                    .map(|(i, &(name, on))| Item::entry(start + i, self.block_line(name, on))),
            );
        } else {
            let blocks = self
                .blocks
                .iter()
                .map(|&(name, on)| format!("{} {name}", state_mark(on)))
                .collect::<Vec<_>>()
                .join("  ");
            rows.push(Item {
                line: Line::from(blocks),
                index: None,
            });
        }
        if let Some(line) = self.preview().lines.into_iter().next() {
            rows.push(Item { line, index: None });
        }
        rows
    }
}

fn section(title: &'static str, description: &'static str, active: bool) -> Vec<Item> {
    let marker = if active {
        Span::raw("▌").fg(theme::accent())
    } else {
        Span::raw(" ")
    };
    let title = Line::from(vec![marker, Span::raw(title).bold()]);
    vec![
        Item {
            line: title,
            index: None,
        },
        Item {
            line: Line::from(description),
            index: None,
        },
        Item::heading(""),
    ]
}

pub(super) fn state_mark(on: bool) -> char {
    if on { '✓' } else { '✗' }
}
