use super::{App, Event, Input, Key, KeyEvent, KeyModifiers, Page, TOOLS, widgets};
use crossterm::event::{KeyEventKind, MouseButton, MouseEventKind};

impl App {
    pub(super) fn event(&mut self, event: &Event) {
        if !self.ready || matches!(self.page, Page::Exit | Page::Install) {
            return;
        }
        match event {
            Event::Key(k) if k.kind == KeyEventKind::Press => self.key(*k),
            Event::Mouse(m)
                if m.kind == MouseEventKind::Down(MouseButton::Left) && self.editor.is_none() =>
            {
                if let Some((_, i)) = self
                    .hits
                    .iter()
                    .find(|(r, _)| r.contains((m.column, m.row).into()))
                {
                    self.index = *i;
                }
            }
            _ => (),
        }
    }

    fn key(&mut self, k: KeyEvent) {
        if k.code == Key::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            self.visit(Page::Exit);
            return;
        }
        if self.editor.is_some() {
            self.edit(k);
            return;
        }
        if k.code == Key::Char('q') && self.page != Page::Done {
            self.visit(Page::Exit);
            return;
        }
        self.index = widgets::step(self.index, k.code, self.len());
        match self.page {
            Page::Check if k.code == Key::Enter => self.visit(Page::Tools),
            Page::Tools => self.tools(k.code),
            Page::Models(_) | Page::Settings => self.fields(k.code),
            Page::Plan => self.plan(k.code),
            Page::Done if k.code == Key::Enter => self.visit(Page::Exit),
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
            Key::Enter => self.visit(Page::Models(self.index)),
            Key::Tab if self.form.fields.is_empty() => self.visit(Page::Plan),
            Key::Tab => self.visit(Page::Settings),
            Key::Esc => self.visit(Page::Check),
            _ => (),
        }
    }

    fn fields(&mut self, k: Key) {
        match (self.page, k) {
            (Page::Models(i), Key::Esc | Key::Tab) => {
                self.visit(Page::Tools);
                self.index = i;
            }
            (Page::Models(i), Key::Enter) => {
                self.editor = Some(self.form.models[i][self.index].clone().into());
            }
            (Page::Settings, Key::Enter) => {
                self.editor = Some(self.form.fields[self.index].text.clone().into());
            }
            (Page::Settings, Key::Tab) => self.visit(Page::Plan),
            (Page::Settings, Key::Esc) => self.visit(Page::Tools),
            _ => (),
        }
    }

    fn edit(&mut self, k: KeyEvent) {
        let Some(mut input) = self.editor.take() else {
            return;
        };
        match k.code {
            Key::Esc => (),
            Key::Enter => self.save(&input),
            _ => {
                widgets::field(&mut input, k, 4096);
                self.editor = Some(input);
            }
        }
    }

    fn save(&mut self, input: &Input) {
        let value = input.value().to_owned();
        let key = match self.page {
            Page::Models(i) => TOOLS[i].models[self.index],
            Page::Settings => self.form.fields[self.index].key,
            _ => return,
        };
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
            match key {
                Key::Enter => self.visit(Page::Install),
                Key::Esc => self.undo = Some(false),
                _ => (),
            }
            return;
        }
        if key == Key::Char('u') && self.undo.is_some() {
            self.undo = Some(true);
            return;
        }
        if !self.error.is_empty() {
            if key == Key::Enter {
                self.page = Page::Install;
            }
            return;
        }
        match key {
            Key::Esc if self.form.fields.is_empty() => self.visit(Page::Tools),
            Key::Esc => self.visit(Page::Settings),
            Key::Enter => self.visit(Page::Install),
            Key::Right | Key::Left => {
                if let Some((i, start)) = self.selected() {
                    self.groups[i].open = key == Key::Right;
                    self.index = start;
                }
            }
            _ => (),
        }
    }
}
