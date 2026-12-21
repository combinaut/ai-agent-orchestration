use super::{App, Error, Key, Mode};
use crate::{
    external::popup::now,
    todo::{editor::Action, remind_until},
    tui::readings::date,
};

pub(in crate::tui) fn tomorrow() -> Option<f64> {
    let day = jiff::ZonedDateTime::now().date().tomorrow().ok()?;
    Some(
        day.at(9, 0, 0, 0)
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .ok()?
            .timestamp()
            .as_duration()
            .as_secs_f64(),
    )
}
pub(in crate::tui) fn reminder(entry: &mut Option<String>, key: Key) -> Option<String> {
    if let Some(text) = entry {
        match key {
            Key::Char(c) if text.len() < 16 => text.push(c),
            Key::Backspace => {
                text.pop();
            }
            Key::Enter => return Some(text.clone()),
            _ => {}
        }
    } else {
        match key {
            Key::Char(c @ '1'..='5') => return Some(format!("pick{c}")),
            Key::Char('t') => *entry = Some(String::new()),
            _ => {}
        }
    }
    None
}

impl App {
    pub(super) fn paste(&mut self, text: &str) -> Result<(), Error> {
        if !matches!(&self.mode, Mode::Answer(e) if e.options.is_empty()) {
            return Ok(());
        }
        for c in text.chars().take(513) {
            self.edit(Key::Char(if c.is_control() { ' ' } else { c }))?;
        }
        Ok(())
    }

    pub(super) fn edit(&mut self, key: Key) -> Result<(), Error> {
        if key == Key::Esc {
            self.status = if matches!(self.mode, Mode::Answer(_)) {
                "answer cancelled".into()
            } else {
                String::new()
            };
            self.finish();
            return Ok(());
        }
        if self.gone {
            return Ok(());
        }
        self.status.clear();
        self.apply(key)
    }
    fn apply(&mut self, key: Key) -> Result<(), Error> {
        match &mut self.mode {
            Mode::List => return Ok(()),
            Mode::Answer(e) => {
                let c = match key {
                    Key::Char(c) => c,
                    Key::Enter => '\n',
                    Key::Backspace => '\x08',
                    _ => return Ok(()),
                };
                let Action::Send(value) = e.key(c) else {
                    self.status.clone_from(&e.error);
                    return Ok(());
                };
                self.status = self.store.answer(&e.row, &value)?.into();
            }
            Mode::Remind(row, entry) => {
                let Some(choice) = reminder(entry, key) else {
                    return Ok(());
                };
                let Some(time) = remind_until(&choice, now(), tomorrow().unwrap_or_default())
                    .filter(|t| *t > 0.)
                else {
                    self.status = "use minutes or hours, e.g. 30m or 3h".into();
                    return Ok(());
                };
                self.store.reminder(row, Some(time))?;
                self.status = format!("will remind you at {}", date(time, "%H:%M"));
            }
        }
        self.finish();
        Ok(())
    }

    fn finish(&mut self) {
        self.mode = Mode::List;
        self.gone = false;
        self.reload();
    }
}
