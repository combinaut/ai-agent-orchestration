use super::{App, Editor, Error, Event, Hit, Key, Mode, window};
use crossterm::event::{MouseButton, MouseEventKind};
use ratatui::layout::Position;

impl App {
    pub(super) fn input(&mut self, event: &Event) -> Result<bool, Error> {
        if let Event::Mouse(mouse) = event {
            match mouse.kind {
                MouseEventKind::ScrollUp => self.scroll(-3),
                MouseEventKind::ScrollDown => self.scroll(3),
                MouseEventKind::Down(MouseButton::Left) => {
                    return self.click(Position::new(mouse.column, mouse.row));
                }
                _ => {}
            }
            return Ok(false);
        }
        if let Event::Paste(text) = event {
            self.paste(text);
            return Ok(false);
        }
        let Some(key) = window::key(event) else {
            return Ok(false);
        };
        self.key(key)
    }
    fn key(&mut self, key: Key) -> Result<bool, Error> {
        if key == Key::Char('\x03') {
            return Ok(true);
        }
        if matches!(self.mode, Mode::List) && matches!(key, Key::Char('q' | 'Q')) {
            return Ok(false);
        }
        if matches!(key, Key::PageUp | Key::PageDown) {
            self.scroll(if key == Key::PageUp { -5 } else { 5 });
            return Ok(false);
        }
        self.track = true;
        if !matches!(self.mode, Mode::List) {
            self.edit(key)?;
            return Ok(false);
        }
        if key == Key::Esc {
            return Ok(true);
        }
        self.browse(key)?;
        Ok(false)
    }

    fn scroll(&mut self, by: isize) {
        self.track = false;
        self.top = self.top.saturating_add_signed(by);
    }

    fn click(&mut self, pos: Position) -> Result<bool, Error> {
        let Some(&(_, hit)) = self.hits.iter().find(|(r, _)| r.contains(pos)) else {
            return Ok(false);
        };
        self.track = true;
        self.digits.clear();
        if !matches!(self.mode, Mode::List) {
            if let Hit::Edit(key) = hit {
                self.edit(key)?;
            }
            return Ok(false);
        }
        match hit {
            Hit::Select(index) => self.select(index),
            Hit::Act(index, key) => {
                self.index = index;
                self.browse(key)?;
            }
            Hit::Show => self.browse(Key::Char('s'))?,
            Hit::Close => return Ok(true),
            Hit::Edit(_) => {}
        }
        Ok(false)
    }

    fn select(&mut self, index: usize) {
        self.index = index.min(self.items.len().saturating_sub(1));
        if self.show && self.items.get(self.index).is_some_and(|i| !i.later) {
            self.show = false;
            self.reload();
        }
    }

    fn digit(&mut self, c: char) {
        self.digits.push(c);
        let mut n = self.digits.parse::<usize>().unwrap_or_default();
        if n == 0 || n > self.items.len() {
            self.digits = c.to_string();
            n = self.digits.parse().unwrap_or_default();
        }
        if n > 0 && n <= self.items.len() {
            self.select(n - 1);
        }
    }

    fn browse(&mut self, key: Key) -> Result<(), Error> {
        self.status.clear();
        if let Key::Char(c @ '0'..='9') = key {
            self.digit(c);
            return Ok(());
        }
        self.digits.clear();
        match key {
            Key::Up => self.select(self.index.saturating_sub(1)),
            Key::Down => self.select(self.index + 1),
            Key::Char('s') => {
                self.show = !self.show;
                self.reload();
            }
            _ => self.act(key)?,
        }
        Ok(())
    }
    fn act(&mut self, key: Key) -> Result<(), Error> {
        let Some(item) = self.items.get(self.index) else {
            return Ok(());
        };
        let row = &item.row;
        match key {
            Key::Char('c') if item.queued => self.status = self.store.cancel(&row.id)?.into(),
            Key::Char('c') => self.status = "select an answer that is not delivered yet".into(),
            _ if item.queued => {
                self.status = "this answer is not delivered yet; c cancels it".into();
            }
            Key::Char('a') if !row.answerable() => {
                self.status = "Press Enter to answer in the pane".into();
                return Ok(());
            }
            Key::Char('a') => {
                self.mode = Mode::Answer(Editor::new(row));
                return Ok(());
            }
            Key::Char('r' | 'd') if row.in_pane() => {
                self.status = "Press Enter to answer in the pane".into();
                return Ok(());
            }
            Key::Char('r') if item.later => {
                self.store.reminder(row, None)?;
                self.status = "reminder cancelled".into();
            }
            Key::Char('r') => {
                self.mode = Mode::Remind(row.clone(), None);
                return Ok(());
            }
            Key::Char('d') => self.status = self.store.dismiss(row)?.into(),
            Key::Enter => self.status = self.store.focus(row),
            _ => return Ok(()),
        }
        self.show &= !item.later;
        self.reload();
        Ok(())
    }
}
