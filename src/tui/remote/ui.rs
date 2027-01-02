use super::layout;
use crate::tui::window;
use crossterm::event::{Event, KeyCode as Key, KeyEventKind, KeyModifiers};
use ratatui::{
    DefaultTerminal,
    layout::Margin,
    widgets::{Paragraph, Wrap},
};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

type Monitor = Box<dyn FnMut(&mut Ui) -> io::Result<()>>;

pub(crate) struct Ui {
    pub(crate) popup: bool,
    pub(crate) monitor: Option<Monitor>,
    pub(crate) route_warning: Option<String>,
    pub(super) blocked: bool,
    screen: window::Screen,
    pub(super) terminal: DefaultTerminal,
    pub(crate) stop: Arc<AtomicBool>,
}

pub(crate) fn quit() -> io::Error {
    io::ErrorKind::Interrupted.into()
}

impl Ui {
    pub(crate) fn enter() -> io::Result<Self> {
        let stop = window::signals()?;
        let (screen, terminal) = window::Screen::enter()?;
        Ok(Self {
            popup: false,
            monitor: None,
            route_warning: None,
            blocked: true,
            screen,
            terminal,
            stop,
        })
    }

    pub(crate) fn qr_size(&self) -> io::Result<(u16, u16)> {
        if std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty()) {
            return Ok((0, 0));
        }
        let size = self.terminal.size()?;
        Ok((size.width, size.height))
    }

    pub(crate) fn draw(&mut self, title: &str, body: &str, keys: &str) -> io::Result<()> {
        crossterm::execute!(io::stdout(), crossterm::terminal::BeginSynchronizedUpdate)?;
        let (title, body, keys) = if let Some(error) = self.route_warning.as_deref() {
            ("Cannot check the private route", error, "q quit   Esc quit")
        } else {
            (title, body, keys)
        };
        self.terminal.draw(|frame| {
            let area = frame.area().inner(Margin {
                horizontal: 2,
                vertical: 0,
            });
            let (text, fits) = layout(title, body, keys, area.width, area.height);
            self.blocked = !fits || self.route_warning.is_some();
            frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), area);
        })?;
        crossterm::execute!(io::stdout(), crossterm::terminal::EndSynchronizedUpdate)
    }

    pub(crate) fn key(&mut self) -> io::Result<Option<Key>> {
        match self.read_key()? {
            Some(Key::Esc) => Err(quit()),
            key => Ok(key),
        }
    }

    pub(super) fn read_key(&mut self) -> io::Result<Option<Key>> {
        if self.stop.load(Ordering::Relaxed) || !window::connected() {
            return Err(quit());
        }
        if let Some(mut check) = self.monitor.take() {
            check(self)?;
            self.monitor = Some(check);
        }
        let Some(Event::Key(key)) = self.screen.0.next()? else {
            return Ok(None);
        };
        let ctrl_c = key.modifiers.contains(KeyModifiers::CONTROL) && key.code == Key::Char('c');
        if ctrl_c {
            return Err(quit());
        }
        if key.code == Key::Esc {
            return Ok(Some(Key::Esc));
        }
        if key.kind == KeyEventKind::Release
            || key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Ok(None);
        }
        if self.blocked || self.route_warning.is_some() {
            return match key.code {
                Key::Char('q') => Err(quit()),
                _ => Ok(None),
            };
        }
        Ok(Some(key.code))
    }

    pub(crate) fn wait(&mut self, until: Instant) -> io::Result<Option<char>> {
        while Instant::now() < until {
            match self.key()? {
                Some(Key::Char('q')) => return Err(quit()),
                Some(Key::Char(c)) => return Ok(Some(c)),
                _ => {}
            }
        }
        Ok(None)
    }

    pub(crate) fn retry(&mut self, message: &str) -> io::Result<()> {
        loop {
            self.draw("Check setup", message, "r try again   Esc quit")?;
            match self.key()? {
                Some(Key::Char('r')) => return Ok(()),
                Some(Key::Char('q')) => return Err(quit()),
                _ => {}
            }
        }
    }

    pub(crate) fn choose(
        &mut self,
        title: &str,
        message: &str,
        top: &str,
        bottom: &str,
    ) -> io::Result<bool> {
        let mut first = true;
        loop {
            let (a, b) = if first { ("›", " ") } else { (" ", "›") };
            let body = format!("{message}\n\n{a} {top}\n{b} {bottom}");
            self.draw(title, &body, "↑↓ move   Enter pick   Esc quit")?;
            match self.key()? {
                Some(Key::Up | Key::Down) => first = !first,
                Some(Key::Enter) => return Ok(first),
                Some(Key::Char('q')) => return Err(quit()),
                _ => {}
            }
        }
    }

    pub(crate) fn confirm(&mut self, title: &str, message: &str, yes: &str) -> io::Result<()> {
        if self.choose(title, message, yes, "No, stop here")? {
            Ok(())
        } else {
            Err(quit())
        }
    }

    pub(crate) fn input(&mut self, title: &str, initial: &str) -> io::Result<String> {
        self.entry(title, "", initial, false)?.ok_or_else(quit)
    }

    pub(crate) fn entry(
        &mut self,
        title: &str,
        hint: &str,
        initial: &str,
        back: bool,
    ) -> io::Result<Option<String>> {
        let keys = if back {
            "Type to replace   Enter accept   Tab back   Esc quit"
        } else {
            "Type to replace   Enter accept   Esc quit"
        };
        let mut value = initial.to_owned();
        let mut fresh = true;
        loop {
            let mut body = format!("› {value}▏");
            if !hint.is_empty() {
                body.push('\n');
                body.push_str(hint);
            }
            self.draw(title, &body, keys)?;
            match self.key()? {
                Some(Key::Tab) if back => return Ok(None),
                Some(Key::Enter) => return Ok(Some(value)),
                Some(Key::Backspace) => {
                    value.pop();
                }
                Some(Key::Char(c)) if !c.is_control() && value.len() < 128 => {
                    value = append(value, fresh, c);
                }
                _ => continue,
            }
            fresh = false;
        }
    }
}

fn append(mut value: String, fresh: bool, c: char) -> String {
    if fresh {
        value.clear();
    }
    value.push(c);
    value
}
