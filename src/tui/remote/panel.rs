use super::{Ui, row, symbol, theme};
use crate::{domain::remote::DeviceName, tui::window};
use crossterm::event::KeyCode as Key;
use ratatui::{
    Frame,
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
};
use std::{fmt::Write, io};

#[cfg(test)]
mod tests;

pub(crate) struct Phone {
    pub(crate) name: DeviceName,
    pub(crate) detail: String,
}

#[derive(Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Off,
    Foreground,
    Ready,
    Unavailable,
    Adding,
}

#[derive(Default)]
pub(crate) struct Page {
    pub(crate) mode: Mode,
    pub(crate) address: String,
    pub(crate) login: String,
    pub(crate) note: String,
    pub(crate) phones: Vec<Phone>,
    pub(crate) pairing: Option<(String, u64)>,
}

impl Page {
    pub(crate) fn adding(origin: &str, code: &str, seconds: u64, saved: bool) -> Self {
        let mut page = Self {
            mode: Mode::Adding,
            address: format!("{origin}/pair"),
            ..Self::default()
        };
        if saved {
            page.note = super::SAVED.into();
        } else if seconds == 0 {
            page.note = "Finish on your device, or go back to try again.".into();
        } else {
            page.pairing = Some((code.into(), seconds));
        }
        page
    }

    fn keys(&self) -> String {
        let keys = match self.mode {
            Mode::Ready => "s stop sharing · a add a device",
            Mode::Unavailable => "s stop sharing · r restart",
            Mode::Off => "s start sharing",
            Mode::Foreground => "",
            Mode::Adding => "b back",
        };
        if self.phones.is_empty() {
            return keys.into();
        }
        [keys, "↑↓ select · x lock out"]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    fn draw(&self, f: &mut Frame<'_>, selected: usize) -> bool {
        if let Some((code, seconds)) = &self.pairing {
            return pairing(f, &self.address, code, *seconds);
        }
        let title = match self.mode {
            Mode::Ready | Mode::Foreground => "Remote is on",
            Mode::Unavailable => "Remote needs attention",
            Mode::Off => "Remote is off",
            Mode::Adding => "3 of 3 · Pair your device",
        };
        let mut body = format!("{}\n{}\n", self.address, self.note);
        for (i, phone) in self.phones.iter().enumerate() {
            let arrow = if i == selected { "›" } else { " " };
            let _ = write!(body, "\n{arrow} {}   {}", phone.name.as_str(), phone.detail);
        }
        if self.phones.is_empty() && self.mode == Mode::Ready {
            body.push_str("\nNo devices paired.");
        }
        message(f, title, &body, &self.keys())
    }
}

fn frame(f: &mut Frame<'_>, title: &str, keys: &str) -> Rect {
    let area = f.area();
    let row = |y| Rect::new(0, y, area.width, 1);
    f.render_widget(Line::from(window::tab(title, true, true)), row(0));
    window::divider(f, row(1));
    let last = area.height.saturating_sub(1);
    let close = if keys == "b back" {
        "esc cancel"
    } else {
        "esc close"
    };
    window::buttons(f, row(last), None, close, true);
    f.render_widget(
        Line::styled(keys, theme::HINT),
        window::text_area(row(last.saturating_sub(1))),
    );
    window::text_area(Rect::new(0, 2, area.width, area.height.saturating_sub(4)))
}

fn message(f: &mut Frame<'_>, title: &str, body: &str, keys: &str) -> bool {
    let area = frame(f, title, keys);
    let text = ratatui::text::Text::from(body.lines().map(row).collect::<Vec<_>>());
    let content = Paragraph::new(text).wrap(Wrap { trim: false });
    if area.width == 0
        || content.line_count(area.width) > usize::from(area.height)
        || Line::from(keys).width() > usize::from(area.width)
    {
        f.render_widget(ratatui::widgets::Clear, f.area());
        let first = body.lines().next().unwrap_or_default();
        let compact = format!("{title}\n{first}\nMake the window bigger.");
        f.render_widget(Paragraph::new(compact).wrap(Wrap { trim: false }), f.area());
        return false;
    }
    f.render_widget(content, area);
    true
}

fn pairing(f: &mut Frame<'_>, url: &str, code: &str, seconds: u64) -> bool {
    let title = "3 of 3 · Pair your device";
    let area = frame(f, title, "b back");
    let timer = format!("{}:{:02} left", seconds / 60, seconds % 60);
    let prompt = format!("Enter this code\n{code}\n{timer}\nTap Create passkey");
    let fallback = format!("Open this link in Safari on your device\n{url}\n{prompt}");
    let Some(qr) = symbol(url) else {
        return message(f, title, &fallback, "b back");
    };
    let width = u16::try_from(qr.lines().next().unwrap_or("").chars().count()).unwrap_or(u16::MAX);
    let height = u16::try_from(qr.lines().count()).unwrap_or(u16::MAX);
    if area.width < width + 23 || area.height < height + 1 || url.len() > usize::from(area.width) {
        return message(f, title, &fallback, "b back");
    }
    for (line, y) in qr.lines().zip(area.y..) {
        f.render_widget(row(line), Rect::new(area.x, y, width, 1));
    }
    f.render_widget(url, Rect::new(area.x, area.y + height, area.width, 1));
    f.render_widget(
        "Scan with Camera",
        Rect::new(area.x + width + 3, area.y + height / 2 - 3, 21, 1),
    );
    f.render_widget(
        Paragraph::new(prompt),
        Rect::new(area.x + width + 3, area.y + height / 2 - 1, 20, 4),
    );
    true
}

impl Ui {
    fn paint(&mut self, draw: impl FnOnce(&mut Frame<'_>) -> bool) -> io::Result<()> {
        crossterm::execute!(io::stdout(), crossterm::terminal::BeginSynchronizedUpdate)?;
        self.terminal.draw(|f| self.blocked = !draw(f))?;
        crossterm::execute!(io::stdout(), crossterm::terminal::EndSynchronizedUpdate)
    }

    pub(crate) fn show(&mut self, page: &Page, selected: usize) -> io::Result<()> {
        let monochrome = page.pairing.is_some() && self.qr_size()? == (0, 0);
        if monochrome {
            crossterm::style::force_color_output(true);
        }
        let result = self.paint(|f| page.draw(f, selected));
        if monochrome {
            crossterm::style::force_color_output(false);
        }
        result
    }

    pub(crate) fn message(&mut self, title: &str, body: &str, keys: &str) -> io::Result<()> {
        self.paint(|f| message(f, title, body, keys))
    }

    pub(crate) fn ask(&mut self, question: &str) -> io::Result<bool> {
        loop {
            self.message("Remote", question, "y yes · n or Esc keep")?;
            match self.read(true)? {
                Some(Key::Char('y')) => return Ok(true),
                Some(Key::Char('n') | Key::Esc) => return Ok(false),
                Some(Key::Char('q')) if self.foreground => return Ok(false),
                Some(Key::Char('q')) => return Err(super::ui::quit()),
                _ => {}
            }
        }
    }
}
