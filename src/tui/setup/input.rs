use super::{App, Event, Input, Key, KeyEvent, KeyModifiers, Page, TOOLS, widgets};
use crossterm::event::{KeyEventKind, MouseButton, MouseEventKind};

impl App {
    pub(super) fn event(&mut self, event: &Event) {
        if !self.ready || matches!(self.page, Page::Exit | Page::Install) {
            return;
        }
        match event {
            Event::Key(k) if k.kind == KeyEventKind::Press => self.key(*k),
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                self.click((m.column, m.row).into());
            }
            _ => (),
        }
    }

    fn click(&mut self, pos: ratatui::layout::Position) {
        if self.buttons.back.contains(pos) {
            self.back();
        } else if self.buttons.next.contains(pos) {
            self.next();
        } else if let Some((_, i)) = self.hits.iter().find(|(r, _)| r.contains(pos)) {
            self.index = *i;
        }
    }

    fn key(&mut self, k: KeyEvent) {
        if k.code == Key::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            self.visit(Page::Exit);
            return;
        }
        match k.code {
            Key::Enter => return self.next(),
            Key::Esc | Key::BackTab => return self.back(),
            Key::Char(_) | Key::Backspace
                if matches!(self.page, Page::Settings | Page::Models(_)) =>
            {
                return self.edit(k);
            }
            Key::Char('q') if self.page != Page::Done => return self.visit(Page::Exit),
            _ => (),
        }
        self.index = widgets::step(self.index, k.code, self.len());
        match self.page {
            Page::Tools => self.tools(k.code),
            Page::Plan => self.plan(k.code),
            _ => (),
        }
    }

    pub(super) fn len(&self) -> usize {
        match self.page {
            Page::Tools => TOOLS.len(),
            Page::Models(_) => 2,
            Page::Settings => self.form.fields.len(),
            Page::Plan => self
                .groups
                .iter()
                .map(|g| 1 + usize::from(g.open) * g.rows.len())
                .sum(),
            _ => 0,
        }
    }

    fn tools(&mut self, k: Key) {
        match k {
            Key::Char(' ') if self.index != 0 => self.form.enabled[self.index] ^= true,
            Key::Right => self.visit(Page::Models(self.index)),
            _ => (),
        }
    }

    fn edit(&mut self, k: KeyEvent) {
        let (key, text) = match self.page {
            Page::Models(i) => (
                TOOLS[i].models[self.index],
                &self.form.models[i][self.index],
            ),
            Page::Settings => {
                let field = &self.form.fields[self.index];
                (field.key, &field.text)
            }
            _ => return,
        };
        let mut input = Input::from(text.clone());
        widgets::field(&mut input, k, 4096);
        let value = input.value().to_owned();
        if let Some(field) = self.form.fields.iter_mut().find(|f| f.key == key) {
            field.text.clone_from(&value);
        }
        if let Page::Models(i) = self.page {
            self.form.models[i][self.index] = value;
        } else if let Some(i) = TOOLS[0].models.iter().position(|k| *k == key) {
            self.form.models[0][i] = value;
        }
    }

    pub(super) fn selected(&self) -> Option<(usize, usize)> {
        let mut start = 0;
        for (i, g) in self.groups.iter().enumerate() {
            let end = start + usize::from(g.open) * g.rows.len();
            if self.index <= end {
                return Some((i, start));
            }
            start = end + 1;
        }
        None
    }

    fn plan(&mut self, key: Key) {
        if self.undo == Some(true) {
            return;
        }
        if key == Key::Char('u') && self.undo.is_some() {
            self.undo = Some(true);
            return;
        }
        if !self.error.is_empty() {
            return;
        }
        let Some((i, start)) = self.selected() else {
            return;
        };
        self.groups[i].open = match key {
            Key::Right => true,
            Key::Left => false,
            _ => return,
        };
        self.index = start;
    }
}
