use crossterm::event::{KeyCode as Key, KeyEvent, KeyModifiers};
use ratatui::{
    text::Line,
    widgets::{Paragraph, Wrap},
};
use tui_input::{Input, InputRequest};

pub(super) mod picks;
pub(in crate::tui) mod wrap;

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

#[cfg(test)]
#[test]
fn wide_character_fits_on_its_own_line() {
    let (head, tail) = wrap::split_at_width("界a".into(), 1);
    assert_eq!(head.to_string(), "界");
    assert_eq!(tail.to_string(), "a");
}

#[cfg(test)]
#[test]
fn wrap_pair_keeps_short_and_wraps_wide_or_narrow() {
    assert_eq!(
        wrap::wrap_pair("   ", "key".into(), 10, "val".into(), 20)[0].to_string(),
        "   key    val"
    );
    let wrapped = wrap::wrap_pair("   ", "key".into(), 10, "alpha beta gamma delta".into(), 30);
    assert_eq!(
        wrapped.iter().map(ToString::to_string).collect::<Vec<_>>(),
        vec!["   key    alpha beta gamma", "          delta"]
    );
    let narrow = wrap::wrap_pair("   ", "key".into(), 29, "alpha beta gamma".into(), 44);
    assert_eq!(
        narrow.iter().map(ToString::to_string).collect::<Vec<_>>(),
        vec!["   key", "   alpha beta gamma"]
    );
}

#[cfg(test)]
#[test]
fn wrap_long_unbroken_token_is_linear_and_exact() {
    let long = "a".repeat(65_536);
    let start = std::time::Instant::now();
    let lines = wrap::wrap_indented(&Line::from("   "), long.into(), 3, 44);
    let elapsed = start.elapsed();
    assert_eq!(lines.len(), 65_536_usize.div_ceil(41));
    assert!(
        elapsed < std::time::Duration::from_millis(250),
        "wrapping 64 KiB took {elapsed:?}"
    );
}
