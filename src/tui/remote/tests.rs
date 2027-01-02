use super::*;
use Problem::*;

#[test]
fn each_failure_names_the_next_action() {
    for (issue, text) in [
        (Phone, "switch it on, then scan again"),
        (Port(8765), "port 8765. Close it, then press r"),
        (Replace("target"), "shares target at this address"),
        (Unknown, "public or has a setup orch does not know"),
        (Login("owner"), "sign in to Tailscale as owner"),
        (Https, "Click Enable HTTPS"),
        (Changed, "Remove them and pair again?"),
        (Expired, "Press n for a new one"),
        (Damaged("file"), "cannot read file"),
        (Log("file"), "move file away"),
        (Off, "tailscale serve --https=443 off"),
    ] {
        assert!(issue.text().contains(text), "{text}");
    }
}

#[test]
fn pairing_symbol_encodes_only_the_address_and_falls_back_to_text() {
    let url = "https://mac.demo.ts.net";
    let full = pair(url, "2222-2222", 110, 40);
    let second = pair(url, "3333-3333", 110, 40);
    assert_eq!(full.replace("2222-2222", "3333-3333"), second);
    assert!(full.contains(&symbol(url).unwrap()));
    assert!(pair(url, "2222-2222", 28, 10).contains(url));
}

#[test]
fn links_are_fixed() {
    for url in [MAC, DNS, "https://login.tailscale.com/a/abcdef123456"] {
        assert!(allowed(url));
    }
    for url in [
        "https://login.tailscale.com.evil.org/",
        "file:///tmp",
        "https://example.org",
    ] {
        assert!(!allowed(url));
    }
}

#[test]
fn setup_logo_gives_way_to_content() {
    let view = |height| {
        layout(
            "Remote is on",
            "✔ paired",
            "a add a device   q switch off",
            100,
            height,
        )
        .0
        .to_string()
    };
    assert!(view(32).contains("▄▀█"));
    assert!(!view(5).contains("▄▀█"));
    assert!(view(5).contains("q switch off"));
}

#[test]
fn qr_field_includes_the_quiet_zone_in_true_color() {
    use ratatui::{
        buffer::Buffer,
        layout::Rect,
        style::Color,
        widgets::{Paragraph, Widget, Wrap},
    };
    let url = "https://mac.demo.ts.net";
    let width = u16::try_from(QrCode::new(url).unwrap().width() + 8).unwrap();
    let area = Rect::new(0, 0, 50, 40);
    let mut buffer = Buffer::empty(area);
    let image = symbol(url).unwrap();
    let (text, _) = layout("Pair", &image, "", area.width, area.height);
    Paragraph::new(text)
        .wrap(Wrap { trim: false })
        .render(area, &mut buffer);
    for position in Rect::new(0, 2, width, width.div_ceil(2)).positions() {
        let cell = &buffer[position];
        assert_eq!(cell.bg, Color::Rgb(255, 255, 255));
        assert_eq!(cell.fg, Color::Rgb(0, 0, 0));
    }
}

#[test]
fn a_short_window_explains_how_to_see_the_keys() {
    let text = layout(
        "Pair your device",
        &"long line of instructions ".repeat(14),
        "n new code   q switch off   Esc quit",
        26,
        12,
    )
    .0
    .to_string();
    assert!(text.contains("bigger"), "{text}");
}
