use crossterm::event::{KeyCode as Key, KeyEvent, KeyModifiers};
use ratatui::{
    text::Line,
    widgets::{Paragraph, Wrap},
};
use tui_input::{Input, InputRequest};

pub(super) mod picks;

pub(super) fn step(index: usize, key: Key, len: usize) -> usize {
    match key {
        Key::Up | Key::Char('K') => index.saturating_sub(1),
        Key::Down | Key::Char('J') => (index + 1).min(len.saturating_sub(1)),
        _ => index,
    }
}

pub(super) fn field(text: &mut Input, key: KeyEvent, limit: usize) {
    let request = match key.code {
        Key::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => InputRequest::DeleteLine,
        Key::Char(c)
            if !c.is_control()
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                && text.value().chars().count() < limit =>
        {
            InputRequest::InsertChar(c)
        }
        Key::Backspace => InputRequest::DeletePrevChar,
        _ => return,
    };
    text.handle(request);
}

pub(super) fn paragraph(line: Line<'_>) -> Paragraph<'_> {
    Paragraph::new(line).wrap(Wrap { trim: false })
}

pub(super) fn height(p: &Paragraph<'_>, width: u16) -> u16 {
    u16::try_from(p.line_count(width))
        .unwrap_or(u16::MAX)
        .max(1)
}

#[cfg(test)]
#[test]
fn field_limits_characters_and_allows_clear_at_capacity() {
    let mut text = Input::default();
    for c in "éab".chars() {
        field(
            &mut text,
            KeyEvent::new(Key::Char(c), KeyModifiers::NONE),
            2,
        );
    }
    assert_eq!(text.value(), "éa");
    field(
        &mut text,
        KeyEvent::new(Key::Char('u'), KeyModifiers::CONTROL),
        2,
    );
    assert_eq!(text.value(), "");
}
