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
        self.toggle();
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
            Some(Question::Setting(i)) => {
                return edit(&mut self.form.fields[i].text, k, &mut self.editing);
            }
            Some(Question::Model(i, role)) => {
                return edit(&mut self.form.models[i][role], k, &mut self.editing);
            }
            _ => (),
        }
        match k.code {
            Key::Char('q') if self.stage != Stage::Done => self.visit(Stage::Exit),
            Key::Char('u') if self.stage == Stage::Plan && self.undo.is_some() => {
                self.undo = Some(true);
            }
            _ => self.index = widgets::step(self.index, k.code, self.options()),
        }
    }

    pub(super) fn options(&self) -> usize {
        if self.active() == Some(Question::Tools) {
            TOOLS.len()
        } else {
            0
        }
    }
}

fn edit(value: &mut String, k: KeyEvent, editing: &mut bool) {
    let typed = matches!(k.code, Key::Char(c) if !c.is_control())
        && !k
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    if typed && !*editing {
        value.clear();
    }
    *editing |= typed
        || k.code == Key::Backspace
        || k.code == Key::Char('u') && k.modifiers.contains(KeyModifiers::CONTROL);
    let mut input = Input::from(value.clone());
    widgets::field(&mut input, k, 4096);
    input.value().clone_into(value);
}
