mod view;
use super::{App, Error, Result, Tab, catalog::sidebar::DISPLAY};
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
    display: bool,
    index: usize,
}

impl App {
    pub(super) fn sidebar_open(&self) -> bool {
        self.tab == Tab::Sidebar && self.query.is_none()
    }
    pub(super) fn sidebar_key(&mut self, key: Key) {
        self.notice = self
            .sidebar
            .handle(key)
            .unwrap_or_else(|e| format!("Sidebar: {e}"));
    }
}

impl Panel {
    pub(super) fn hint(&self) -> &'static str {
        if self.display {
            "←→ tab · ↑↓ select · Space change · e order · a Apply · r reset · q close"
        } else {
            "←→ tab · ↑↓ select · Shift+↑↓ move · c colour · e display · a Apply · r reset · q close"
        }
    }
    pub(super) fn changes(&self) -> usize {
        self.edits.as_ref().map_or(0, Edits::changes)
    }
    pub(super) fn open(&mut self) -> String {
        if self.changes() > 0 {
            return String::new();
        }
        self.reset().unwrap_or_else(|e| format!("Sidebar: {e}"))
    }
    pub(super) fn set(&mut self, data: &Snapshot, mut groups: Groups, icons: &'static str) {
        self.names = labels::order_labels(data);
        for row in DISPLAY.iter() {
            row.normalize(&mut groups, icons);
        }
        if !self.display {
            self.index = self.index.min(groups.order.len().saturating_sub(1));
        }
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
        if key == Key::Char('s') {
            return Ok(String::new());
        }
        let Some(edits) = &mut self.edits else {
            return Ok(OFFLINE.into());
        };
        let count = if self.display {
            DISPLAY.len()
        } else {
            edits.groups.order.len()
        };
        match key {
            Key::Char('e') => {
                self.display = !self.display;
                self.index = 0;
            }
            Key::Up | Key::Down => self.index = step(self.index, key, count),
            Key::Char(' ') | Key::Enter if self.display => {
                DISPLAY[self.index].cycle(&mut edits.groups);
            }
            _ if !self.display => self.order_key(key),
            _ => (),
        }
        Ok(String::new())
    }

    fn order_key(&mut self, key: Key) {
        let Some(edits) = &mut self.edits else { return };
        let Some(id) = edits.groups.order.get(self.index).cloned() else {
            return;
        };
        match key {
            Key::Char('c') => edits.cycle_color(&id),
            Key::Char('K' | 'J') => {
                let next = step(self.index, key, edits.groups.order.len());
                edits.groups.order.swap(self.index, next);
                self.index = next;
            }
            _ => (),
        }
    }
}
