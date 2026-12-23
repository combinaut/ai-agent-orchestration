use super::{App, Editor, Focus, Kind, Row, editor::label};
use crate::{domain::settings::value::separator, tui::theme::clean};
use ratatui::{style::Stylize, text::Line};
use unicode_width::UnicodeWidthStr;

pub(super) mod entries;
mod search;
use search::search_line;

pub(super) struct Item {
    pub line: Line<'static>,
    pub index: Option<usize>,
}

impl Item {
    pub(super) fn marked(mut self, selected: bool, at_edge: bool) -> Line<'static> {
        if self.index.is_some() {
            let marker = if selected { "▸ " } else { "  " };
            self.line.spans.insert(0, marker.into());
        } else if at_edge
            && self
                .line
                .spans
                .first()
                .is_some_and(|s| !s.content.starts_with(' '))
        {
            self.line.spans.insert(0, " ".into());
        }
        self.line
    }

    pub(super) fn heading(text: &str) -> Self {
        Self {
            line: Line::from(text.to_owned()).bold(),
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
            return (entries::entries(e), e.index);
        }
        if let Focus::Edit(row, Editor::Pick(picker)) = &self.focus {
            let items = entries::picks(row.name, &picker.choices);
            return (items, picker.index);
        }
        if self.sidebar_open() {
            return self.sidebar.items(self.page, width);
        }
        if self.status_open() {
            return self.status_items();
        }
        let visible = self.visible();
        let mut items = Vec::new();
        let mut section = "";
        for (i, row) in visible.into_iter().enumerate() {
            self.heading(&mut items, &mut section, row);
            let line = self.value_line(row, width);
            let line = if self.query.is_some() && !matches!(self.focus, Focus::Edit(..)) {
                search_line(&line, usize::from(width.saturating_sub(2)))
            } else {
                line
            };
            items.push(Item::entry(i, line));
            if self.query.is_none() {
                items.extend(read_only(row));
            }
        }
        if items.is_empty() {
            items.push(Item::heading("no setting matches"));
        }
        (items, self.index)
    }

    fn heading(&self, items: &mut Vec<Item>, previous: &mut &'static str, row: Row) {
        let title = if self.query.is_some() {
            row.page.title()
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

    fn value_line(&self, row: Row, width: u16) -> String {
        let setting = row.setting;
        let name = if self.query.is_some() {
            setting.key
        } else {
            row.name
        };
        let note = self.draft.note(setting);
        let value = self.display(row);
        let line = format!("{name:<26}{value}");
        let column = 58.min(usize::from(width).saturating_sub(note.width() + 2));
        if note.is_empty() || line.width() >= column {
            return line;
        }
        format!("{line}{}{note}", " ".repeat(column - line.width()))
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
                Editor::List(_) | Editor::Pick(_) => String::new(),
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

fn read_only(row: Row) -> impl Iterator<Item = Item> {
    super::catalog::READ_ONLY
        .iter()
        .filter(move |entry| entry.after == row.setting.key)
        .map(|entry| Item::heading(&format!("  {:<26}{}", entry.name, entry.value)))
}
