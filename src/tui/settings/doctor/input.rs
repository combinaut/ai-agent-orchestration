use super::{App, Button, Mode};
use crate::tui::widgets::step;
use crossterm::event::KeyCode as Key;
impl App {
    pub(in crate::tui::settings) fn doctor_click(&mut self, button: Button) {
        if !self.doctor_open() {
            return;
        }
        let key = match button {
            Button::Fix(i) if self.doctor.mode == Mode::Overview => {
                self.doctor.index = i;
                Key::Enter
            }
            Button::Run if self.doctor.mode == Mode::Preview => Key::Enter,
            Button::Cancel if self.doctor.mode != Mode::Overview => Key::Esc,
            _ => return,
        };
        self.doctor_key(key);
    }
    pub(in crate::tui::settings) fn doctor_key(&mut self, key: Key) -> bool {
        let d = &mut self.doctor;
        if d.mode != Mode::Overview {
            match key {
                Key::Esc if d.mode == Mode::Log && d.checks.is_empty() => d.open(),
                Key::Esc => d.enter(Mode::Overview),
                Key::Enter if d.mode == Mode::Preview && d.plan.armed => self.run_fixes(),
                Key::Up => d.scroll = d.scroll.saturating_sub(1),
                Key::Down => d.scroll = d.scroll.saturating_add(1),
                Key::Char('q') => return false,
                _ => (),
            }
            return true;
        }
        match key {
            Key::Left | Key::Right | Key::Esc | Key::Char('q' | '/') => return false,
            Key::Up | Key::Down => d.index = step(d.index, key, d.checks.len() + 1),
            Key::Char('l') if d.has_log() => {
                d.enter(Mode::Log);
            }
            Key::Char('i') if !d.advice.is_empty() => d.enter(Mode::Advice),
            _ if !d.idle() => (),
            Key::Char('i') if d.ai => d.start(true),
            Key::Char('r') => d.open(),
            Key::Char('f') => d.preview(0),
            Key::Enter => d.preview(d.index),
            _ => (),
        }
        true
    }
}
