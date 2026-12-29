use super::{App, Editor, Focus, Hit, Page, Result, Row, editor::choices};
use crate::tui::widgets::step;

mod browse;
use crossterm::event::{
    Event, KeyCode as Key, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};

impl App {
    pub(in crate::tui) fn event(&mut self, event: &Event) {
        if !self.ready || self.finished() {
            return;
        }
        let result = match event {
            Event::Key(k)
                if k.kind == KeyEventKind::Repeat && k.code == Key::Enter && self.doctor_open() =>
            {
                return;
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => self.key(*k),
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                self.click(m.column, m.row)
            }
            Event::Mouse(m)
                if matches!(
                    m.kind,
                    MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                ) =>
            {
                self.scroll_update(m.kind);
                Ok(())
            }
            _ => return,
        };
        if let Err(e) = result {
            self.notice = e.to_string();
        }
    }

    fn scroll_update(&mut self, kind: MouseEventKind) {
        if !self.update_open()
            || !matches!(self.focus, Focus::Browse)
            || !self
                .hits
                .iter()
                .any(|(_, hit)| matches!(hit, Hit::PageHeading))
        {
            return;
        }
        let key = if kind == MouseEventKind::ScrollUp {
            Key::Up
        } else {
            Key::Down
        };
        self.update.scroll_key(key);
    }

    fn key(&mut self, mut key: KeyEvent) -> Result<()> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == Key::Char('c') {
            self.focus = Focus::Exit;
            return Ok(());
        }
        if matches!(key.code, Key::Char('q' | 'Q'))
            && matches!(self.focus, Focus::Browse | Focus::Close)
        {
            return Ok(());
        }
        self.notice.clear();
        if self.sidebar.picking() {
            self.sidebar.pick_key(key.code);
            return Ok(());
        }
        key.code = shifted(key);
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

    pub(super) fn edit(&mut self, key: KeyEvent) -> Result<()> {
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
            if row.page == Page::Order {
                self.save_name(row)?;
            }
        } else {
            return Ok(());
        }
        self.focus = Focus::Browse;
        Ok(())
    }

    fn close(&mut self, key: Key) -> Result<()> {
        match key {
            Key::Esc => self.focus = Focus::Browse,
            Key::Char('w') if self.doctor_open() => return self.apply(),
            Key::Char('a') => return self.apply(),
            Key::Char('s') => self.focus = Focus::Exit,
            _ => (),
        }
        Ok(())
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
            Key::Enter if row.page == Page::Status => {
                self.visit(row.page);
            }
            Key::Enter => self.open(row)?,
            Key::Char('r') => {
                self.draft.revert(row.setting);
                self.refresh();
            }
            Key::Char('u') => {
                self.stage(row, super::editor::pick::default_value(row.setting))?;
                self.refresh();
            }
            Key::Char(' ') => self.toggle(row)?,
            _ => (),
        }
        Ok(())
    }

    pub(super) fn open(&mut self, row: Row) -> Result<()> {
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

fn shifted(key: KeyEvent) -> Key {
    match (key.modifiers.contains(KeyModifiers::SHIFT), key.code) {
        (true, Key::Up) => Key::Char('K'),
        (true, Key::Down) => Key::Char('J'),
        (_, code) => code,
    }
}
