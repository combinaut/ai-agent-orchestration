mod colour;
mod view;
use super::{App, Error, Result, catalog::sidebar::DISPLAY};
use crate::{
    domain::agents::{Groups, Snapshot, sidebar::Edits},
    external::sidebar::Session,
    tui::{sidebar::labels, widgets::step},
};
use crossterm::event::KeyCode as Key;
use std::{collections::HashMap, io};

const OFFLINE: &str = "Open settings in Herdr to edit the sidebar.";
type Saved = (Snapshot, Groups, &'static str);

#[derive(Default)]
pub(super) struct Panel {
    pub(super) session: Option<Session>,
    edits: Option<Edits>,
    names: HashMap<String, String>,
    picker: Option<super::editor::pick::Picker>,
    index: usize,
}

impl App {
    pub(super) fn sidebar_open(&self) -> bool {
        self.appearance_open() && self.section == super::appearance::Section::Sidebar
    }
    pub(super) fn sidebar_key(&mut self, key: Key) {
        self.notice = self
            .sidebar
            .handle(key)
            .unwrap_or_else(|e| format!("Sidebar: {e}"));
    }
}

impl Panel {
    pub(super) fn hint(&self) -> String {
        let action = if self.architect_count() > 0 {
            "↵ edit  ⇧↑↓ move  c colour  "
        } else if self.count() > 0 {
            "↵ edit  "
        } else {
            ""
        };
        format!("sidebar: {action}⇥ next section")
    }

    fn architect_count(&self) -> usize {
        self.edits
            .as_ref()
            .map_or(0, |edits| edits.groups.order.len())
    }

    pub(super) fn count(&self) -> usize {
        self.edits
            .as_ref()
            .map_or(0, |edits| edits.groups.order.len() + DISPLAY.len())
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
        self.reset().unwrap_or_else(|e| format!("Sidebar: {e}"))
    }
    pub(super) fn set(&mut self, data: &Snapshot, mut groups: Groups, icons: &'static str) {
        self.names = labels::order_labels(data);
        for row in DISPLAY.iter() {
            row.normalize(&mut groups, icons);
        }
        self.index = self
            .index
            .min((groups.order.len() + DISPLAY.len()).saturating_sub(1));
        self.edits = Some(Edits::new(groups));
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
        self.index = 0;
        let icons = session.default_icons(&groups);
        self.set(&data, groups, icons);
        Ok(String::new())
    }
    fn handle(&mut self, key: Key) -> io::Result<String> {
        if key == Key::Char('r') {
            return self.reset();
        }
        let architects = self.architect_count();
        let count = self.count();
        let Some(edits) = &mut self.edits else {
            return Ok(OFFLINE.into());
        };
        match key {
            Key::Up | Key::Down => self.index = step(self.index, key, count),
            Key::Char(' ') | Key::Enter if self.index >= architects => {
                DISPLAY[self.index - architects].cycle(&mut edits.groups);
            }
            Key::Char('c') => self.open_picker(),
            Key::Char('K' | 'J') => self.order_key(key),
            _ => (),
        }
        Ok(String::new())
    }

    fn order_key(&mut self, key: Key) {
        let Some(edits) = &mut self.edits else { return };
        if self.index < edits.groups.order.len() {
            let next = step(self.index, key, edits.groups.order.len());
            edits.groups.order.swap(self.index, next);
            self.index = next;
        }
    }
}
