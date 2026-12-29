mod colour;
mod names;
mod view;
use super::{
    App, Error, Page, Result,
    catalog::sidebar::{DISPLAY, options},
};
use crate::{
    domain::agents::{Groups, Snapshot, sidebar::Edits},
    external::sidebar::Session,
    tui::{sidebar::labels, widgets::step},
};
use crossterm::event::KeyCode as Key;
use std::io;

const OFFLINE: &str = "Open settings in Herdr to edit the sidebar.";
type Saved = (Snapshot, Groups, &'static str);

#[derive(Default)]
pub(super) struct Panel {
    pub(super) session: Option<Session>,
    edits: Option<Edits>,
    picker: Option<super::editor::pick::Picker>,
    index: usize,
    format: crate::domain::agents::name_format::NameFormat,
}

impl App {
    pub(super) fn sidebar_open(&self) -> bool {
        self.page.is_sidebar() && self.query.is_none()
    }
    pub(super) fn sidebar_key(&mut self, key: Key) {
        if let Some(row) = self.name_row() {
            if key == Key::Enter {
                self.notice = self
                    .open(row)
                    .err()
                    .map_or_else(String::new, |e| e.to_string());
                return;
            }
            if key == Key::Char(' ') {
                return;
            }
        }
        self.notice = self
            .sidebar
            .handle(self.page, key)
            .unwrap_or_else(|e| format!("Sidebar: {e}"));
    }
}

impl Panel {
    pub(super) fn hint(&self, page: Page) -> &'static str {
        if page == Page::Order && self.name_index().is_some() {
            return "Enter edit  / filter";
        }
        if self.edits.is_none() {
            return "/ filter";
        }
        if self.index < self.architect_count(page) {
            return "Shift+↑↓ move  c colour  r revert sidebar  / filter";
        }
        "Enter change  Space toggle  r revert  / filter"
    }

    fn architect_count(&self, page: Page) -> usize {
        self.edits
            .as_ref()
            .filter(|_| page == Page::Order)
            .map_or(0, Edits::count)
    }

    pub(super) fn pending(&self, page: Page) -> bool {
        self.edits.as_ref().is_some_and(|edits| {
            (page == Page::Order && edits.order_changed())
                || options(page).any(|row| edits.option_changed(row.key))
        })
    }

    pub(super) fn select(&mut self, index: usize) {
        self.index = index;
    }

    pub(super) fn changes(&self) -> usize {
        self.edits.as_ref().map_or(0, Edits::changes)
    }
    pub(super) fn open(&mut self) -> String {
        if self.changes() > 0 || (self.session.is_none() && self.edits.is_some()) {
            return String::new();
        }
        self.reset().unwrap_or_else(|e| match e.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => {
                "Sidebar: Herdr is not running.".into()
            }
            _ => format!("Sidebar: {e}"),
        })
    }
    pub(super) fn set(&mut self, data: &Snapshot, mut groups: Groups, icons: &'static str) {
        let names = labels::order_labels(data, &groups);
        for row in DISPLAY.iter() {
            row.normalize(&mut groups, icons);
        }
        self.edits = Some(Edits::new(groups, names));
    }
    pub(super) fn write(&self) -> Result<Option<Saved>> {
        let Some(edits) = self.edits.as_ref().filter(|edits| edits.changes() > 0) else {
            return Ok(None);
        };
        let session = self.session.as_ref().ok_or_else(|| Error(OFFLINE.into()))?;
        let (data, groups) = session
            .edit(edits)
            .map_err(|e| Error(format!("Sidebar: {e}")))?;
        let icons = session.default_icons(&groups);
        Ok(Some((data, groups, icons)))
    }
    fn reset(&mut self) -> io::Result<String> {
        if let Some(edits) = self.edits.as_mut().filter(|edits| edits.changes() > 0) {
            edits.reset();
            self.index = 0;
            return Ok(String::new());
        }
        let Some(session) = &self.session else {
            return Ok(OFFLINE.into());
        };
        let (data, groups) = session.load()?;
        self.format = crate::external::settings::name_format();
        self.index = 0;
        let icons = session.default_icons(&groups);
        self.set(&data, groups, icons);
        Ok(String::new())
    }
    fn handle(&mut self, page: Page, key: Key) -> io::Result<String> {
        if key == Key::Char('r') {
            return self.reset();
        }
        let architects = self.architect_count(page);
        let settings = Self::name_count(page);
        let count = architects
            + settings
            + if self.edits.is_some() {
                options(page).count()
            } else {
                0
            };
        if matches!(key, Key::Up | Key::Down) {
            self.index = step(self.index, key, count);
            return Ok(String::new());
        }
        self.index = self.index.min(count.saturating_sub(1));
        let Some(edits) = &mut self.edits else {
            return Ok(OFFLINE.into());
        };
        match key {
            Key::Char(' ') | Key::Enter if self.index >= architects + settings => {
                if let Some(row) = options(page).nth(self.index - architects - settings) {
                    row.cycle(&mut edits.groups);
                }
            }
            Key::Char('c') if page == Page::Order => self.open_picker(),
            Key::Char('K' | 'J') if page == Page::Order => self.order_key(key),
            _ => (),
        }
        Ok(String::new())
    }

    fn order_key(&mut self, key: Key) {
        let Some(edits) = &mut self.edits else { return };
        if self.index < edits.count() {
            let next = step(self.index, key, edits.count());
            edits.move_architect(self.index, next);
            self.index = next;
        }
    }
}

#[cfg(test)]
mod tests;
