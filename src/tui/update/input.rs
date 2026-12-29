use super::Picker;
use super::{App, Key, Mode, state, window};
use crate::{
    external::popup::now,
    todo::remind_until,
    tui::todo::{reminder, tomorrow},
};
use crossterm::event::{Event, MouseButton, MouseEventKind};
use ratatui::Frame;
use std::io;

impl App {
    fn choice(&mut self, until: Option<f64>) -> bool {
        if self.mode == Mode::Popup
            && let Some(tag) = &self.tag
            && let Err(e) = state::decide(tag, until)
        {
            self.status = e.to_string();
            return false;
        }
        true
    }
    fn key(&mut self, key: Key) -> bool {
        if key == Key::Char('\x03') {
            return true;
        }
        if matches!(key, Key::Char('q' | 'Q')) && !matches!(self.picker, Picker::Open(Some(_))) {
            return false;
        }
        self.valid();
        self.status.clear();
        if key == Key::Esc && matches!(self.picker, Picker::Open(_)) {
            self.picker = Picker::Closed;
            return false;
        }
        if !matches!(self.picker, Picker::Open(Some(_))) && self.scroll_key(key) {
            return false;
        }
        if let Picker::Open(entry) = &mut self.picker {
            let Some(choice) = reminder(entry, key) else {
                return false;
            };
            let Some(until) = remind_until(&choice, now(), tomorrow().unwrap_or_default()) else {
                self.status = "Enter a duration such as 30m or 3h.".into();
                return false;
            };
            return self.choice(Some(until));
        }
        match key {
            Key::Esc if self.pending => return true,
            Key::Esc => return self.choice(None),
            Key::Char('u') if self.offered() => self.apply(),
            Key::Char('r') if self.offered() => self.picker = Picker::Open(None),
            _ => {}
        }
        false
    }
    pub(in crate::tui) fn scroll_key(&mut self, key: Key) -> bool {
        let page = self.page_height.max(1);
        match key {
            Key::Down => self.scroll = self.scroll.saturating_add(1),
            Key::Up => self.scroll = self.scroll.saturating_sub(1),
            Key::PageDown => self.scroll = self.scroll.saturating_add(page),
            Key::PageUp => self.scroll = self.scroll.saturating_sub(page),
            _ => return false,
        }
        true
    }
    pub(in crate::tui) fn click(&self, x: u16, y: u16) -> Option<Key> {
        self.hits
            .iter()
            .find(|(r, _)| r.contains((x, y).into()))
            .map(|(_, key)| *key)
    }
}
impl window::Panel for App {
    fn ready(&mut self) -> io::Result<bool> {
        self.open();
        Ok(true)
    }
    fn tick(&mut self) -> bool {
        self.poll();
        false
    }
    fn draw(&mut self, f: &mut Frame) {
        self.paint(f, f.area());
    }
    fn event(&mut self, event: &Event) -> bool {
        let key = match event {
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                self.click(m.column, m.row)
            }
            Event::Mouse(m) if m.kind == MouseEventKind::ScrollUp => Some(Key::Up),
            Event::Mouse(m) if m.kind == MouseEventKind::ScrollDown => Some(Key::Down),
            _ => window::key(event),
        };
        key.is_some_and(|k| self.key(k))
    }
}

#[test]
fn escape_closes_and_q_keeps_the_popup_open() {
    use window::Panel;

    let mut app = App::default().standalone(true);
    app.open();
    for key in ['q', 'Q'] {
        assert!(!app.event(&Event::Key(Key::Char(key).into())));
    }
    assert!(app.event(&Event::Key(Key::Esc.into())));
}
