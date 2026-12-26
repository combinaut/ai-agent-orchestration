use super::{App, Event, Input, Key, KeyEvent, KeyModifiers, Question, Stage, TOOLS, widgets};
use crossterm::event::{KeyEventKind, MouseButton, MouseEventKind};

impl App {
    pub(super) fn event(&mut self, event: &Event) {
        if !self.ready || self.stage == Stage::Exit {
            return;
        }
        if matches!(event, Event::Key(k) if k.code == Key::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL))
        {
            if matches!(self.stage, Stage::Verify | Stage::Done) {
                self.outcome = super::startup::Outcome::Finished;
            }
            self.visit(Stage::Exit);
            return;
        }
        if self.stage == Stage::Install {
            if matches!(event, Event::Key(k) if k.code == Key::Esc) {
                self.visit(Stage::Exit);
            }
            return;
        }
        if self.confirm == super::Confirmation::Stop {
            if let Event::Key(k) = event
                && k.kind == KeyEventKind::Press
            {
                self.confirm_stop(k.code);
            }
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

    fn confirm_stop(&mut self, key: Key) {
        match key {
            Key::Esc => {
                self.confirm = if self.confirm == super::Confirmation::Stop {
                    super::Confirmation::None
                } else {
                    super::Confirmation::Stop
                }
            }
            Key::Enter if self.confirm == super::Confirmation::Stop => self.visit(Stage::Exit),
            _ => (),
        }
    }

    fn click(&mut self, pos: ratatui::layout::Position) {
        let Some((_, i)) = self.hits.iter().find(|(r, _)| r.contains(pos)) else {
            return;
        };
        self.list.select(Some(*i));
        if self.active() == Some(Question::Tools) {
            self.toggle();
        }
    }

    fn toggle(&mut self) {
        let selected = self.selected();
        if selected != 0 {
            self.form.enabled[selected] ^= true;
        }
    }

    fn key(&mut self, k: KeyEvent) {
        match k.code {
            Key::Tab if self.options() > 0 => {
                self.list
                    .select(Some((self.selected() + 1) % self.options()));
            }
            Key::Enter => self.enter(),
            Key::Esc if !matches!(self.stage, Stage::Done | Stage::Verify) => {
                self.confirm = super::Confirmation::Stop;
            }
            Key::Esc => {
                self.outcome = super::startup::Outcome::Finished;
                self.visit(Stage::Exit);
            }
            key if self.stage == Stage::Done => self.done_scroll.key(key),
            _ => self.input(k),
        }
    }

    fn enter(&mut self) {
        match self.active() {
            Some(Question::Setting(i)) => {
                if self.form.fields[i].text.trim().is_empty() {
                    self.form.fields[i].text = self.initial.clone();
                }
                if let Some(error) = self.setting_error(i) {
                    self.error = error.into();
                    return;
                }
                self.answer();
            }
            Some(Question::Model(i, role)) => self.enter_model(i, role),
            _ => self.answer(),
        }
    }

    fn enter_model(&mut self, i: usize, role: usize) {
        if let Some(text) = self.other.take() {
            self.error.clear();
            if text.is_empty() && self.model_choices(i, role).len() == 1 {
                self.answer();
            } else if text.is_empty() {
                self.list.select(Some(0));
                self.editing = false;
            } else if !super::TOOLS[i].valid_model(&text) {
                self.error = "Use a model ID without spaces or shell characters.".into();
                self.other = Some(text);
            } else {
                self.form.models[i][role] = text;
                self.answer();
            }
            return;
        }
        let choices = self.model_choices(i, role);
        if let Some(choice) = choices.into_iter().nth(self.selected()) {
            if let Some(id) = choice.value {
                self.form.models[i][role] = id;
                self.answer();
            } else {
                self.other = Some(String::new());
                self.editing = true;
            }
        }
    }

    fn input(&mut self, k: KeyEvent) {
        match self.active() {
            Some(Question::Tools) if k.code == Key::Char(' ') => return self.toggle(),
            Some(Question::Setting(i)) => {
                self.error.clear();
                return edit(&mut self.form.fields[i].text, k, &mut self.editing);
            }
            Some(Question::Model(..)) if self.other.is_some() => {
                if let Some(text) = &mut self.other {
                    edit(text, k, &mut self.editing);
                }
                return;
            }
            Some(Question::Model(..)) => {
                self.step_list(k.code);
                return;
            }
            _ => (),
        }
        self.step_list(k.code);
    }

    fn step_list(&mut self, key: Key) {
        let len = self.options();
        if len == 0 {
            return;
        }
        match key {
            Key::Up | Key::Char('k' | 'K') => self.list.select_previous(),
            Key::Down | Key::Char('j' | 'J') => {
                self.list.select(Some((self.selected() + 1).min(len - 1)));
            }
            _ => (),
        }
    }

    pub(super) fn selected(&self) -> usize {
        self.list.selected().unwrap_or(0)
    }

    pub(super) fn options(&self) -> usize {
        match self.active() {
            Some(Question::Tools) => TOOLS.len(),
            Some(Question::Model(i, role)) if self.other.is_none() => {
                self.model_choices(i, role).len()
            }
            _ => 0,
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
