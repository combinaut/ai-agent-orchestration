use super::{App, Button, Mode};
use crate::tui::widgets::step;
use crossterm::event::KeyCode as Key;
use std::time::{Duration, Instant};

const ENTER_PAUSE: Duration = Duration::from_millis(600);

#[derive(Default, PartialEq, Eq)]
pub(super) enum Selection {
    #[default]
    First,
    User,
}

impl App {
    pub(in crate::tui::settings) fn doctor_click(&mut self, button: Button) {
        if !self.doctor_open() {
            return;
        }
        let key = match button {
            Button::Select(i) if self.doctor.mode == Mode::Overview => {
                self.doctor.selection = Selection::User;
                self.doctor.index = i;
                self.doctor.selected_top = u16::MAX;
                return;
            }
            Button::Fix(0) if self.doctor.mode == Mode::Overview => Key::Char('f'),
            Button::Fix(i) if self.doctor.mode == Mode::Overview => {
                self.doctor.index = i;
                Key::Enter
            }
            Button::Run if self.doctor.mode == Mode::Preview && self.doctor.plan.armed => {
                self.run_fixes();
                return;
            }
            Button::Cancel if self.doctor.mode != Mode::Overview => Key::Esc,
            _ => return,
        };
        self.doctor_key(key);
    }
    pub(in crate::tui::settings) fn doctor_key(&mut self, key: Key) -> bool {
        if self.doctor.mode != Mode::Overview {
            return self.detail_key(key);
        }
        let d = &mut self.doctor;
        match key {
            Key::Left | Key::Right | Key::Esc | Key::Char('/') => return false,
            Key::Up | Key::Down if !d.checks.is_empty() => {
                d.selection = Selection::User;
                d.index = step(d.index.saturating_sub(1), key, d.checks.len()) + 1;
                d.selected_top = u16::MAX;
            }
            Key::PageUp | Key::PageDown => d.page_scroll(key),
            Key::Char('l') if d.has_log() => {
                d.enter(Mode::Log);
            }
            Key::Char('i') if !d.advice.is_empty() => d.enter(Mode::Advice),
            _ if !d.idle() => (),
            Key::Char('i') if d.ai => d.start(true),
            Key::Char('r') => d.open(),
            Key::Char('f') if d.fix_available(0) => d.preview(0),
            Key::Enter if d.index > 0 && d.fix_available(d.index) => {
                d.preview(d.index);
                d.plan.last_enter = Some(Instant::now());
            }
            _ => (),
        }
        true
    }
    fn detail_key(&mut self, key: Key) -> bool {
        let d = &mut self.doctor;
        match key {
            Key::Char('l') if d.mode == Mode::Result => d.enter(Mode::Log),
            Key::Esc if d.mode == Mode::Log && !d.report.is_empty() => d.enter(Mode::Result),
            Key::Esc if d.mode == Mode::Result && d.checks.is_empty() => d.open(),
            Key::Esc => d.enter(Mode::Overview),
            Key::Enter if d.mode == Mode::Preview && d.plan.armed => {
                let now = Instant::now();
                let last = d.plan.last_enter.replace(now);
                if last.is_none_or(|time| now.duration_since(time) >= ENTER_PAUSE) {
                    self.run_fixes();
                } else {
                    d.plan.wait = true;
                }
            }
            Key::PageUp | Key::PageDown => d.page_scroll(key),
            Key::Up => d.scroll = d.scroll.saturating_sub(1),
            Key::Down => d.scroll = d.scroll.saturating_add(1),
            _ => (),
        }
        true
    }
}

impl super::Panel {
    fn page_scroll(&mut self, key: Key) {
        let step = self.page_height.saturating_sub(1).max(1);
        self.scroll = if key == Key::PageDown {
            self.scroll.saturating_add(step)
        } else {
            self.scroll.saturating_sub(step)
        };
    }
}
