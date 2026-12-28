use super::{App, window};
use crossterm::event::{Event, KeyCode as Key, MouseButton, MouseEventKind};

impl App {
    pub(super) fn set_providers(&mut self, providers: Vec<crate::Provider>) {
        if self.providers == providers {
            return;
        }
        let selected = self.tab.checked_sub(1).and_then(|i| self.providers.get(i));
        let next = providers.iter().position(|p| Some(p) == selected);
        self.providers = providers;
        self.select(next.map_or(0, |i| i + 1));
    }

    pub(super) fn input(&mut self, event: &Event) -> bool {
        if let Event::Mouse(m) = event {
            match m.kind {
                MouseEventKind::ScrollDown => self.scroll = self.scroll.saturating_add(3),
                MouseEventKind::ScrollUp => self.scroll = self.scroll.saturating_sub(3),
                MouseEventKind::Down(MouseButton::Left)
                    if self.close.contains((m.column, m.row).into()) =>
                {
                    return true;
                }
                MouseEventKind::Down(MouseButton::Left) if m.row == 0 && !self.close.is_empty() => {
                    self.click(usize::from(m.column));
                }
                _ => {}
            }
        }
        let count = self.providers.len() + 1;
        match window::key(event) {
            Some(Key::Esc | Key::Char('\x03')) => return true,
            Some(Key::Char('r')) => self.refresh(true),
            Some(Key::Home) => self.scroll = 0,
            Some(Key::End) => self.scroll = usize::MAX,
            Some(Key::Up) => self.scroll = self.scroll.saturating_sub(1),
            Some(Key::Down) => self.scroll = self.scroll.saturating_add(1),
            Some(Key::PageUp) => self.scroll = self.scroll.saturating_sub(self.page),
            Some(Key::PageDown) => self.scroll = self.scroll.saturating_add(self.page),
            Some(Key::Left) => self.select((self.tab + count - 1) % count),
            Some(Key::Right) => self.select((self.tab + 1) % count),
            Some(Key::Char(c @ '1'..='4')) => self.select(c as usize - '1' as usize),
            _ => {}
        }
        false
    }

    fn click(&mut self, x: usize) {
        let mut start = 0;
        for (i, label) in self.tabs().spans.iter().step_by(2).enumerate() {
            if (start..start + label.width()).contains(&x) {
                self.select(i);
                break;
            }
            start += label.width() + 1;
        }
    }
    fn select(&mut self, tab: usize) {
        if tab > self.providers.len() {
            return;
        }
        self.tab = tab;
        self.scroll = 0;
    }
}
