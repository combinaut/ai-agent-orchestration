use super::{
    App, Editor, Focus, Kind, Row,
    editor::{Entries, label},
};
use crate::{domain::settings::value::separator, tui::theme::clean};
use ratatui::{style::Stylize, text::Line};

pub(super) struct Item {
    pub line: Line<'static>,
    pub index: Option<usize>,
}

impl Item {
    pub(super) fn heading(text: &str) -> Self {
        Self {
            line: Line::from(format!("  {text}")).bold(),
            index: None,
        }
    }
    pub(super) fn entry(index: usize, text: String) -> Self {
        Self {
            line: Line::from(if text.chars().any(char::is_control) {
                clean(&text)
            } else {
                text
            }),
            index: Some(index),
        }
    }
}

impl App {
    pub(super) fn items(&self, width: u16) -> (Vec<Item>, usize) {
        if let Focus::Edit(_, Editor::List(e)) = &self.focus {
            return (entries(e), e.index);
        }
        if self.sidebar_open() {
            return self.sidebar.items();
        }
        if self.status_open() {
            let rows = self.status_rows();
            return (rows, self.index);
        }
        let visible = self.visible();
        let mut items = Vec::new();
        let mut section = "";
        for (i, row) in visible.into_iter().enumerate() {
            self.heading(&mut items, &mut section, row);
            items.push(Item::entry(i, self.value_line(row, width, i == self.index)));
            if self.query.is_none() {
                items.extend(read_only(row));
            }
        }
        if items.is_empty() {
            items.push(Item::heading("no setting matches"));
        }
        (items, self.index)
    }

    fn status_rows(&self) -> Vec<Item> {
        let mut rows = vec![Item::heading("Status line")];
        rows.extend(
            self.blocks
                .iter()
                .enumerate()
                .map(|(i, &(b, on))| Item::entry(i, self.block_line(b, on, i))),
        );
        rows.push(Item::heading(""));
        let mut preview = Line::from("    ");
        if let Some(line) = self.preview().lines.into_iter().next() {
            preview.spans.extend(line.spans);
        }
        rows.push(Item {
            line: preview,
            index: None,
        });
        rows
    }
    fn heading(&self, items: &mut Vec<Item>, previous: &mut &'static str, row: Row) {
        let title = if self.query.is_some() {
            super::TABS[row.tab as usize].1
        } else {
            row.section
        };
        if *previous == title {
            return;
        }
        if !previous.is_empty() {
            items.push(Item::heading(""));
        }
        if self.query.is_none() && title == "Watchers" {
            items.extend(
                [
                    "Guard",
                    "  big_repo · edit in .orchestration.toml",
                    "",
                    "Focus",
                    "  pattern, architect · edit in .orchestration.toml",
                    "",
                ]
                .map(Item::heading),
            );
        }
        items.push(Item::heading(&self.title(row, title)));
        *previous = title;
    }

    fn value_line(&self, row: Row, width: u16, picked: bool) -> String {
        let setting = row.setting;
        let name = if self.query.is_some() {
            setting.key
        } else {
            row.name
        };
        let note = self.draft.note(setting);
        let value = self.display(row);
        let mark = if picked { "  > " } else { "    " };
        let line = format!("{mark}{name:<26}{value}");
        if note.is_empty() || line.len() > 59 || usize::from(width) < 60 + note.len() {
            return line;
        }
        format!("{line:<60}{note}")
    }

    fn display(&self, row: Row) -> String {
        let s = row.setting;
        let kind = s.kind;
        if let Focus::Edit(active, editor) = &self.focus
            && active.setting.key == s.key
        {
            return match editor {
                Editor::Choice(options, i) => format!("‹ {} ›", label(kind, options[*i])),
                Editor::Text(text) => format!("{text}▏"),
                Editor::List(_) => String::new(),
            };
        }
        let value = self.draft.value(s);
        if self.draft.env.contains_key(s.env) {
            return label(Kind::Text, value).into();
        }
        match kind {
            Kind::Blocks if value.is_empty() => "(empty) >".into(),
            Kind::Providers if value.is_empty() => "automatic >".into(),
            Kind::Tiers | Kind::Providers | Kind::Blocks => {
                format!("{} >", value.replace(',', ", "))
            }
            Kind::Paths | Kind::List(_) => count(value, kind),
            _ => label(kind, value).into(),
        }
    }
}

fn count(value: &str, kind: Kind) -> String {
    let n = value
        .split(separator(kind).unwrap_or(','))
        .filter(|s| !s.is_empty())
        .count();
    if n == 1 {
        "1 entry >".into()
    } else {
        format!("{n} entries >")
    }
}

fn entries(e: &Entries) -> Vec<Item> {
    if !e.choices.is_empty() {
        return e
            .choices
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let tick = [' ', 'x'][usize::from(e.items.iter().any(|s| s == v))];
                Item::entry(i, format!("    [{tick}] {v}"))
            })
            .collect();
    }
    let mut rows: Vec<_> = e
        .items
        .iter()
        .enumerate()
        .map(|(i, s)| Item::entry(i, format!("    {s}")))
        .collect();
    if let Some(field) = &e.field {
        if e.index == rows.len() {
            rows.push(Item::heading(""));
        }
        rows[e.index] = Item::entry(e.index, format!("    {field}▏"));
    }
    rows
}

fn read_only(row: Row) -> impl Iterator<Item = Item> {
    super::catalog::READ_ONLY
        .iter()
        .filter(move |entry| entry.after == row.setting.key)
        .map(|entry| Item::heading(&format!("  {:<26}{}", entry.name, entry.value)))
}
