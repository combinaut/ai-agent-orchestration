use super::{App, Event, Input, Key, KeyEvent, KeyModifiers, Mode, reminder, widgets};
use crossterm::event::{KeyEventKind, MouseButton, MouseEvent, MouseEventKind};
use jiff::ZonedDateTime;

impl App {
    pub(super) fn event(&mut self, event: &Event) {
        if matches!(self.mode, Mode::Pending(_) | Mode::Exit) {
            return;
        }
        let key = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => *key,
            Event::Mouse(mouse)
                if matches!(self.mode, Mode::Browse | Mode::Picker | Mode::Sent) =>
            {
                let Some(key) = self.mouse(*mouse) else {
                    return;
                };
                key
            }
            _ => return,
        };
        if key.code == Key::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.mode = Mode::Exit;
            return;
        }
        if matches!(self.mode, Mode::Answer(_) | Mode::Duration(_)) {
            self.edit(key);
            return;
        }
        if !key
            .modifiers
            .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL)
        {
            self.choose(key.code);
        }
    }
    fn mouse(&self, mouse: MouseEvent) -> Option<KeyEvent> {
        let code = match mouse.kind {
            MouseEventKind::ScrollUp => Key::Up,
            MouseEventKind::ScrollDown => Key::Down,
            MouseEventKind::Down(MouseButton::Left)
                if self.view.close.contains((mouse.column, mouse.row).into()) =>
            {
                Key::Esc
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let (_, digit) = self
                    .view
                    .hits
                    .iter()
                    .find(|(r, _)| r.contains((mouse.column, mouse.row).into()))?;
                Key::Char(*digit)
            }
            _ => return None,
        };
        Some(KeyEvent::from(code))
    }
    fn choose(&mut self, key: Key) {
        match key {
            Key::Up => self.view.scroll = self.view.scroll.saturating_sub(1),
            Key::Down => self.view.scroll = self.view.scroll.saturating_add(1).min(self.view.limit),
            Key::Esc if matches!(self.mode, Mode::Browse | Mode::Sent) => self.mode = Mode::Exit,
            Key::Esc => self.cancel(),
            _ if matches!(self.mode, Mode::Picker) => self.pick(key),
            _ if matches!(self.mode, Mode::Sent) => (),
            Key::Char('t') => {
                self.status.clear();
                self.mode = Mode::Answer(Input::default());
            }
            Key::Char('r') => {
                self.status.clear();
                self.mode = Mode::Picker;
            }
            Key::Char('d') => self.finish(None),
            Key::Char(id @ '1'..='9') => match self.doc.question.answer(id) {
                Some(answer) => self.send(&answer),
                None => self.status = format!("No option {id}."),
            },
            _ => (),
        }
    }
    fn cancel(&mut self) {
        if !matches!(self.mode, Mode::Sent) {
            self.mode = Mode::Browse;
            self.status.clear();
        }
    }
    fn pick(&mut self, key: Key) {
        match key {
            Key::Char('t') => self.mode = Mode::Duration(Input::default()),
            Key::Char(n @ '1'..='5') => {
                let index = usize::from(n as u8 - b'0');
                if let Some(until) = reminder::preset(index, &ZonedDateTime::now()) {
                    self.finish(Some(&until));
                }
            }
            _ => (),
        }
    }
    fn edit(&mut self, key: KeyEvent) {
        let duration = matches!(self.mode, Mode::Duration(_));
        let (Mode::Answer(input) | Mode::Duration(input)) = &mut self.mode else {
            return;
        };
        match key.code {
            Key::Esc => self.cancel(),
            Key::Enter => {
                let value = input.value().trim().to_owned();
                if duration {
                    self.submit_time(&value);
                } else if value.is_empty() {
                    self.cancel();
                } else {
                    self.send(&value);
                }
            }
            _ => widgets::field(input, key, 4096),
        }
    }
    fn submit_time(&mut self, value: &str) {
        if let Some(until) = reminder::typed(value, &ZonedDateTime::now()) {
            self.finish(Some(&until));
        } else {
            self.status = reminder::HINT.into();
        }
    }
    fn send(&mut self, value: &str) {
        match self
            .doc
            .answer(value, || self.stop.load(super::Ordering::Relaxed))
        {
            Ok(()) => {
                self.mode = Mode::Sent;
                self.status = format!("Sent: {value}. The Coordinator will pick it up.");
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    fn finish(&mut self, until: Option<&ZonedDateTime>) {
        match self.doc.launch(until) {
            Ok(child) => {
                self.mode = Mode::Pending(child);
                self.status = "Closing the pane...".into();
            }
            Err(e) => {
                self.mode = Mode::Browse;
                self.status = e.to_string();
            }
        }
    }
}
