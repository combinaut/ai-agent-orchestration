use super::{App, Editor, Focus, Result, Row, Tab, editor::choices};
use crate::tui::widgets::{field, step};
use crossterm::event::{
    Event, KeyCode as Key, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};

impl App {
    pub(in crate::tui) fn event(&mut self, event: &Event) {
        if !self.ready || self.finished() {
            return;
        }
        let result = match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => self.key(*k),
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                self.click(m.column, m.row)
            }
            _ => return,
        };
        if let Err(e) = result {
            self.notice = e.to_string();
        }
    }

    fn key(&mut self, mut key: KeyEvent) -> Result<()> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == Key::Char('c') {
            if matches!(self.focus, Focus::Browse) {
                self.notice = "Press q to quit the app".into();
            }
            return Ok(());
        }
        self.notice.clear();
        if key.modifiers.contains(KeyModifiers::SHIFT) {
            key.code = match key.code {
                Key::Up => Key::Char('K'),
                Key::Down => Key::Char('J'),
                k => k,
            };
        }
        match &mut self.focus {
            Focus::Close => self.close(key.code),
            Focus::Filter => {
                self.filter(key);
                Ok(())
            }
            Focus::Edit(..) => self.edit(key),
            Focus::Browse => self.browse(key.code),
            Focus::Exit => Ok(()),
        }
    }

    fn edit(&mut self, key: KeyEvent) -> Result<()> {
        let Focus::Edit(row, editor) = &mut self.focus else {
            return Ok(());
        };
        if key.code == Key::Esc {
            if let Editor::List(e) = editor
                && e.field.take().is_some()
            {
                e.index = e.index.min(e.items.len().saturating_sub(1));
                return Ok(());
            }
        } else if let Some(value) = editor.key(key)? {
            let row = *row;
            self.stage(row, &value)?;
        } else {
            return Ok(());
        }
        self.focus = Focus::Browse;
        Ok(())
    }

    fn close(&mut self, key: Key) -> Result<()> {
        if self.doctor_open() {
            match key {
                Key::Char('a') => return Ok(()),
                Key::Char('w') => return self.save(false),
                _ => (),
            }
        }
        match key {
            Key::Esc => self.focus = Focus::Browse,
            Key::Char('a') => return self.save(false),
            Key::Char('s') => self.focus = Focus::Exit,
            _ => (),
        }
        Ok(())
    }

    fn filter(&mut self, key: KeyEvent) {
        let Some(query) = &mut self.query else { return };
        match key.code {
            Key::Enter if !query.value().is_empty() => self.focus = Focus::Browse,
            Key::Esc | Key::Enter => self.leave_search(),
            _ => {
                field(query, key, 64);
                self.index = 0;
            }
        }
    }

    fn leave_search(&mut self) {
        let selected = self
            .current()
            .filter(|_| self.query.as_ref().is_some_and(|q| !q.value().is_empty()));
        self.visit(selected.map_or(self.tab, |r| r.tab));
        if let Some(row) = selected {
            self.index = self
                .visible()
                .iter()
                .position(|r| r.setting.key == row.setting.key)
                .unwrap_or_default();
        }
    }

    pub(super) fn browse(&mut self, key: Key) -> Result<()> {
        if self.update_open() && self.update.scroll_key(key) {
            return Ok(());
        }
        if self.update_open() && key == Key::Char('u') {
            self.update.apply();
            return Ok(());
        }
        if self.doctor_open() && self.doctor_key(key) {
            return Ok(());
        }
        match key {
            Key::Esc if self.query.is_some() => self.leave_search(),
            Key::Char('q') | Key::Esc => self.quit(),
            Key::Char('a') => return self.save(false),
            Key::Left | Key::Right if self.query.is_none() => self.switch(key == Key::Right),
            Key::Char('/') => {
                self.focus = Focus::Filter;
                self.query = Some(tui_input::Input::default());
                self.index = 0;
            }
            Key::Char('o') if self.tab == Tab::Advanced && self.query.is_none() => {
                self.open_editor = true;
            }
            _ if self.sidebar_open() => self.sidebar_key(key),
            _ => return self.selected(key),
        }
        Ok(())
    }

    fn quit(&mut self) {
        self.focus = if self.draft.edits.is_empty() && self.draft.pending.is_empty() {
            Focus::Exit
        } else {
            Focus::Close
        };
    }

    fn selected(&mut self, key: Key) -> Result<()> {
        let Some(row) = self.current() else {
            return Ok(());
        };
        if self.status_open() {
            return self.status(key, row);
        }
        match key {
            Key::Up | Key::Down => self.index = step(self.index, key, self.visible().len()),
            Key::Enter if row.tab == Tab::StatusLine => self.visit(row.tab),
            Key::Enter => self.open(row)?,
            Key::Char('r') => {
                self.draft.revert(row.setting);
                self.refresh();
            }
            Key::Char('u') => {
                self.stage(row, row.setting.default)?;
                self.refresh();
            }
            Key::Char(' ') => self.toggle(row)?,
            _ => (),
        }
        Ok(())
    }

    fn open(&mut self, row: Row) -> Result<()> {
        self.store.reload(&mut self.draft)?;
        self.draft.writable(row.setting)?;
        self.focus = Focus::Edit(
            row,
            Editor::open(row.setting, self.draft.value(row.setting)),
        );
        Ok(())
    }

    fn toggle(&mut self, row: Row) -> Result<()> {
        let values = choices(row.setting.kind);
        if let Some(next) = super::editor::next_choice(values, &self.draft.value(row.setting)) {
            self.stage(row, values[next])?;
        }
        Ok(())
    }
}
