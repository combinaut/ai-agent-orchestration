use crossterm::event::{KeyCode as Key, KeyEvent, KeyModifiers};
use ratatui::{
    text::Line,
    widgets::{Paragraph, Wrap},
};

pub(super) fn step(index: usize, key: Key, len: usize) -> usize {
    match key {
        Key::Up | Key::Char('K') => index.saturating_sub(1),
        Key::Down | Key::Char('J') => (index + 1).min(len.saturating_sub(1)),
        _ => index,
    }
}

pub(super) fn field(text: &mut String, key: KeyEvent, limit: usize) {
    match key.code {
        Key::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => text.clear(),
        Key::Char(c)
            if !c.is_control()
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                && text.chars().count() < limit =>
        {
            text.push(c);
        }
        Key::Backspace => {
            text.pop();
        }
        _ => (),
    }
}

pub(super) fn paragraph(line: Line<'_>) -> Paragraph<'_> {
    Paragraph::new(line).wrap(Wrap { trim: false })
}

pub(super) fn height(p: &Paragraph<'_>, width: u16) -> u16 {
    u16::try_from(p.line_count(width))
        .unwrap_or(u16::MAX)
        .max(1)
}
