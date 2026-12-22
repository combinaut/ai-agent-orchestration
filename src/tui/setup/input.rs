use super::{App, Event, Input, Key, KeyEvent, KeyModifiers, Question, Stage, TOOLS, widgets};
use crossterm::event::{KeyEventKind, MouseButton, MouseEventKind};

impl App {
    pub(super) fn event(&mut self, event: &Event) {
        if !self.ready || matches!(self.stage, Stage::Exit | Stage::Install) {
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
        let Some((_, i)) = self.hits.iter().find(|(r, _)| r.contains(pos)) else {
            return;
        };
        self.index = *i;
        if self.stage == Stage::Pick {
            self.answer();
        } else {
            self.toggle();
        }
    }

    fn toggle(&mut self) {
        if self.index != 0 {
            self.form.enabled[self.index] ^= true;
        }
    }

    fn key(&mut self, k: KeyEvent) {
        if k.code == Key::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            self.visit(Stage::Exit);
            return;
        }
        match k.code {
            Key::Tab if self.options() > 0 => self.index = (self.index + 1) % self.options(),
            Key::Enter => self.answer(),
            Key::Esc if self.stage == Stage::Plan && self.undo == Some(true) => {
                self.undo = Some(false);
            }
            Key::Esc => self.visit(Stage::Exit),
            _ => self.input(k),
        }
    }

    fn input(&mut self, k: KeyEvent) {
        match self.active() {
            Some(Question::Tools) if k.code == Key::Char(' ') => return self.toggle(),
            Some(Question::Setting(i)) => return edit(&mut self.form.fields[i].text, k),
            Some(Question::Model(i, role)) => return self.model(i, role, k),
            _ => (),
        }
        match k.code {
            Key::Char('q') if self.stage != Stage::Done => self.visit(Stage::Exit),
            Key::Char('u') if self.stage == Stage::Plan && self.undo.is_some() => {
                self.undo = Some(true);
            }
            Key::Char('e')
                if self.stage == Stage::Plan
                    && self.undo != Some(true)
                    && self.error.is_empty() =>
            {
                self.visit(Stage::Pick);
            }
            _ => self.index = widgets::step(self.index, k.code, self.options()),
        }
    }

    pub(super) fn options(&self) -> usize {
        if self.stage == Stage::Pick {
            self.questions().len()
        } else if self.active() == Some(Question::Tools) {
            TOOLS.len()
        } else {
            0
        }
    }

    fn model(&mut self, i: usize, role: usize, k: KeyEvent) {
        let value = &mut self.form.models[i][role];
        edit(value, k);
        if let Some(field) = self
            .form
            .fields
            .iter_mut()
            .find(|f| f.key == TOOLS[i].models[role])
        {
            field.text.clone_from(value);
        }
    }
}

fn edit(value: &mut String, k: KeyEvent) {
    let mut input = Input::from(value.clone());
    widgets::field(&mut input, k, 4096);
    input.value().clone_into(value);
}
