use super::{App, Mode};
use crate::tui::window::Panel;
use crossterm::event::{
    Event, KeyCode as Key, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use unicode_width::UnicodeWidthStr;

pub(super) fn draw(app: &mut App, width: u16, height: u16) -> (String, Buffer) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let text = (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n");
    (text, buffer)
}

pub(super) fn render(app: &mut App, width: u16, height: u16) -> String {
    draw(app, width, height).0
}

fn scroll_event(kind: MouseEventKind) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column: 5,
        row: 5,
        modifiers: KeyModifiers::NONE,
    })
}

pub(super) fn click_event(column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

fn button_pos(screen: &str, width: u16, label: &str) -> (u16, u16) {
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(label))
        .expect("button row present");
    let trimmed = line.trim_start();
    let left = line[..line.len() - trimmed.len()].width();
    let right = usize::from(width) - left - trimmed.width();
    assert!(
        left.abs_diff(right) <= 1,
        "button row for {label:?} not centred (left={left}, right={right}):\n{screen}"
    );
    let col = line[..line.find(label).unwrap()].width();
    (u16::try_from(col).unwrap(), u16::try_from(row).unwrap())
}

#[test]
fn wrapped_bullet_hangs_under_bullet_text() {
    let mut app = super::demo_offer();
    let narrow = render(&mut app, 60, 12);
    assert!(
        narrow.contains("Update available  1.3.1 → 1.4.0"),
        "{narrow}"
    );
    let bullet_row = narrow
        .lines()
        .position(|line| line.contains("• doctor:"))
        .expect("bullet row present");
    let bullet_line = narrow.lines().nth(bullet_row).unwrap();
    let next_line = narrow.lines().nth(bullet_row + 1).unwrap();
    let text_col = bullet_line[..bullet_line.find("doctor:").unwrap()].width();
    let next_col = next_line.chars().take_while(|c| *c == ' ').count();
    assert_eq!(next_col, text_col, "wrapped line did not hang:\n{narrow}");
}

#[test]
fn overflow_shows_scroll_indicators_across_scroll_positions() {
    let mut app = super::demo_offer();
    let top = render(&mut app, 60, 12);
    assert!(
        top.contains("↓ more") && !top.contains("↑ earlier"),
        "{top}"
    );
    assert!(!app.event(&scroll_event(MouseEventKind::ScrollDown)));
    let mid = render(&mut app, 60, 12);
    assert!(mid.contains("↑ earlier · ↓ more"), "{mid}");
    for _ in 0..30 {
        assert!(!app.event(&Event::Key(Key::Down.into())));
    }
    let bottom = render(&mut app, 60, 12);
    assert!(
        bottom.contains("↑ earlier") && !bottom.contains("↓ more"),
        "{bottom}"
    );
}

#[test]
fn popup_snapshots_at_60_80_and_120_columns() {
    for (name, width, height) in [
        ("popup_60", 60, 16),
        ("popup_80", 80, 22),
        ("popup_120", 120, 22),
    ] {
        let mut app = super::demo_offer();
        insta::assert_snapshot!(name, render(&mut app, width, height));
    }
}

#[test]
fn settings_tab_uses_same_cleaned_layout_and_scrolls() {
    let mut app = super::demo_offer();
    app.mode = Mode::Tab;
    let tall = render(&mut app, 72, 12);
    assert!(tall.contains("Update available  1.3.1 → 1.4.0"), "{tall}");
    assert!(tall.contains("↓ more"), "{tall}");
    assert!(!tall.contains("u Update now"), "{tall}");
    let content = app.doc.render(70).lines.len();
    assert_eq!(usize::from(app.rows(72)), content);
    assert!(!tall.contains("g GitHub"), "{tall}");
    assert!(!tall.contains("r Remind"), "{tall}");
    assert!(app.scroll_key(Key::Down));
    let scrolled = render(&mut app, 72, 12);
    assert!(scrolled.contains("↑ earlier"), "{scrolled}");
}

#[test]
fn refresh_only_offer_keeps_notice_after_advice_arrives() {
    use crate::{
        domain::update::{CURRENT, Release},
        external::update::{Offer, advisor::Advice},
    };
    let offer = Offer {
        release: Some(Release::from_version(CURRENT)),
        manual: false,
        notice: Some("Skills and hooks need a refresh. Run orch update apply.".into()),
    };
    let mut doc = super::document::Document::from_offer(&offer);
    doc.append_advice(&Advice {
        models: vec!["- models.claude: opus-4-5 → opus-4-6".into()],
        tools: vec![],
        commands: vec![],
    });
    let text: String = doc
        .render(80)
        .lines
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Skills and hooks need a refresh."), "{text}");
    assert!(text.contains("Newer models"), "{text}");
}

#[test]
fn headline_sanitizes_control_bytes_in_release_tag() {
    use crate::{domain::update::Release, external::update::Offer};
    let offer = Offer {
        release: Some(Release::from_raw("v9.9.9\x1b[31m\x07".into(), None)),
        manual: false,
        notice: None,
    };
    let doc = super::document::Document::from_offer(&offer);
    let headline = doc.render(80).lines[0].to_string();
    assert!(!headline.chars().any(char::is_control), "{headline:?}");
    assert!(
        headline.contains("9.9.9\u{fffd}[31m\u{fffd}"),
        "{headline:?}"
    );
}

#[test]
fn clicking_drawn_close_button_closes_and_lone_close_is_centred() {
    for (width, height) in [(80, 22), (32, 22)] {
        let mut app = super::demo_offer();
        let screen = render(&mut app, width, height);
        let (col, row) = button_pos(&screen, width, "esc close");
        assert!(
            app.event(&click_event(col, row)),
            "width={width}:\n{screen}"
        );
    }

    let mut lone = App::default().standalone(false);
    let screen = render(&mut lone, 60, 10);
    let (col, row) = button_pos(&screen, 60, "esc close");
    assert!(lone.event(&click_event(col, row)), "{screen}");
}
