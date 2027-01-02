use super::*;
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::{Buffer, Cell},
    style::Color,
};
const URL: &str = "https://mac.demo.ts.net/pair";

fn render(w: u16, h: u16) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| {
        pairing(f, URL, "sample", 61);
    })
    .unwrap();
    term.backend().buffer().clone()
}

fn text(buf: &Buffer) -> String {
    buf.content
        .chunks(usize::from(buf.area.width))
        .map(|row| row.iter().map(Cell::symbol).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn small_popup_keeps_the_address_and_timer() {
    let screen = text(&render(42, 10));
    assert!(screen.contains(URL));
    assert!(screen.contains("1:01"));
    assert!(screen.contains("Create passkey"));
    assert!(!screen.contains(['▀', '▄', '█']));
}

#[test]
fn camera_reads_only_the_printed_address() {
    let buf = render(94, 28);
    let screen = text(&buf);
    assert!(screen.contains(URL));
    assert!(screen.contains("sample"));
    let pixels = raster(&buf);
    let mut scanner = quircs::Quirc::default();
    let mut codes = scanner.identify(94 * 4, 28 * 8, &pixels);
    let qr = codes.next().unwrap().unwrap().decode().unwrap();
    assert!(qr.payload == URL.as_bytes());
    assert!(codes.next().is_none());
}

fn raster(buf: &Buffer) -> Vec<u8> {
    let mut pixels = Vec::new();
    for row in buf.content.chunks(94) {
        pixels.extend((0..8).flat_map(|y| row.iter().flat_map(move |c| [pixel(c, y); 4])));
    }
    pixels
}

fn pixel(c: &Cell, y: usize) -> u8 {
    if c.bg != Color::Rgb(255, 255, 255) {
        return 255;
    }
    assert_eq!(c.fg, Color::Rgb(0, 0, 0));
    match c.symbol() {
        "█" => 0,
        "▀" if y < 4 => 0,
        "▄" if y >= 4 => 0,
        _ => 255,
    }
}

#[test]
fn compact_panel_keeps_state_and_address() {
    let mut term = Terminal::new(TestBackend::new(50, 14)).unwrap();
    let page = Page {
        mode: Mode::Ready,
        address: URL.into(),
        phones: vec![Phone {
            name: "Phone".parse().unwrap(),
            detail: "signed in".into(),
        }],
        ..Page::default()
    };
    term.draw(|f| {
        page.draw(f, 0);
    })
    .unwrap();
    let screen = text(term.backend().buffer());
    assert!(screen.contains("Remote is on") && screen.contains(URL));
}
