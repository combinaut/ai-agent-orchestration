use super::{App, window};
use crossterm::event::{Event, KeyCode as Key, MouseButton, MouseEventKind};

impl App {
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
        match window::key(event) {
            Some(Key::Esc | Key::Char('q' | '\x03')) => return true,
            Some(Key::Char('r')) => self.refresh(true),
            Some(Key::Home) => self.scroll = 0,
            Some(Key::End) => self.scroll = usize::MAX,
            Some(Key::Up) => self.scroll = self.scroll.saturating_sub(1),
            Some(Key::Down) => self.scroll = self.scroll.saturating_add(1),
            Some(Key::PageUp) => self.scroll = self.scroll.saturating_sub(self.page),
            Some(Key::PageDown) => self.scroll = self.scroll.saturating_add(self.page),
            Some(Key::Left) => self.select((self.tab + 3) % 4),
            Some(Key::Right) => self.select((self.tab + 1) % 4),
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
        self.tab = tab;
        self.scroll = 0;
    }
}
