use super::*;
use crossterm::event::{MouseButton, MouseEventKind};

#[test]
fn paste_chunks_preserve_utf8_and_embedded_colour_bytes() {
    let text = format!(
        "{}界{}{}",
        "x".repeat(LIMIT - 6),
        "\x1b[?997;2n",
        "y".repeat(LIMIT)
    );
    let stream = format!("\x1b[200~{text}\x1b[201~");
    let mut input = Input {
        watching: true,
        ..Input::default()
    };
    let mut result = String::new();
    let mut rest = stream.as_bytes();
    while !rest.is_empty() {
        let count = rest.len().min(LIMIT - input.bytes.len());
        input.bytes.extend_from_slice(&rest[..count]);
        rest = &rest[count..];
        assert_eq!(input.reply(), None);
        if let Some(Event::Paste(part)) = input.buffered(false) {
            result.push_str(&part);
        } else {
            assert!(input.bytes.len() < LIMIT);
        }
    }
    assert_eq!(result, text);
    assert_eq!(input.bytes, Vec::<u8>::new());
    assert!(!input.pasting);
}

#[test]
fn watching_parses_sgr_mouse_click_scroll_and_split_scheme() {
    let mut input = Input {
        watching: true,
        ..Input::default()
    };
    input.bytes.extend_from_slice(b"\x1b[<0;5;3M\x1b[<65;5;3M");
    let click = input.buffered(false).unwrap();
    assert!(matches!(
        click,
        Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) && m.column == 4 && m.row == 2
    ));
    let scroll = input.buffered(false).unwrap();
    assert!(matches!(
        scroll,
        Event::Mouse(m) if m.kind == MouseEventKind::ScrollDown
    ));
    input.bytes.extend_from_slice(b"\x1b[?997;");
    assert!(input.buffered(false).is_none());
    input.bytes.extend_from_slice(b"2n");
    assert_eq!(input.reply(), Some("light"));
    assert_eq!(input.bytes, Vec::<u8>::new());
}
