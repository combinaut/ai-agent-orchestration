use super::{App, Document};
use crate::{
    domain::update::Release,
    tui::{theme, window::Panel},
};
use crossterm::event::{
    Event, KeyCode as Key, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Modifier};
use std::{cell::RefCell, rc::Rc};
use unicode_width::UnicodeWidthStr;

fn draw(app: &mut App, width: u16, height: u16) -> (String, Buffer) {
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
fn click(column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}
fn locate(screen: &str, needle: &str) -> (u16, u16) {
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(needle))
        .unwrap_or_else(|| panic!("missing {needle:?} in:\n{screen}"));
    let col = line[..line.find(needle).unwrap()].width();
    (u16::try_from(col).unwrap(), u16::try_from(row).unwrap())
}
fn attach_recorder(app: &mut App) -> Rc<RefCell<Vec<String>>> {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&opened);
    app.set_opener(move |url| {
        log.borrow_mut().push(url.to_owned());
        Ok(())
    });
    opened
}

#[test]
fn pr_link_plain_is_styled_clickable_and_beside_click_does_nothing() {
    let mut app = super::demo_offer();
    let opened = attach_recorder(&mut app);

    let (wide, buf) = draw(&mut app, 80, 22);
    let (col, row) = locate(&wide, "#352");
    assert_eq!(buf[(col, row)].fg, theme::accent());
    assert!(buf[(col, row)].modifier.contains(Modifier::UNDERLINED));
    assert!(!app.event(&click(col, row)));
    assert!(!app.event(&click(col.saturating_sub(1), row)));
    assert!(!app.event(&click(col + 4, row)));
    assert_eq!(
        *opened.borrow(),
        vec!["https://github.com/combinaut/ai-agent-orchestration/issues/352"]
    );
}

#[test]
fn pr_link_follows_wrapping_and_scrolling() {
    let mut app = super::demo_offer();
    let opened = attach_recorder(&mut app);

    let (narrow, _) = draw(&mut app, 60, 12);
    let (wcol, wrow) = locate(&narrow, "#345");
    assert!(!app.event(&click(wcol, wrow)));
    assert_eq!(
        *opened.borrow(),
        vec!["https://github.com/combinaut/ai-agent-orchestration/issues/345"]
    );

    opened.borrow_mut().clear();
    for _ in 0..8 {
        assert!(!app.event(&Event::Key(Key::Down.into())));
    }
    let (scrolled, _) = draw(&mut app, 60, 12);
    assert!(!scrolled.contains("#352"), "{scrolled}");
    assert!(!app.event(&click(wcol, wrow)));
    let (scol, srow) = locate(&scrolled, "#349");
    assert!(!app.event(&click(scol, srow)));
    assert_eq!(
        *opened.borrow(),
        vec!["https://github.com/combinaut/ai-agent-orchestration/issues/349"]
    );
}

#[test]
fn cut_off_pr_number_at_narrow_width_is_not_clickable() {
    let body = "* x ([#362](https://github.com/combinaut/ai-agent-orchestration/issues/362))";
    let release = Release::from_raw("v1.5.1".into(), Some(body.into()));
    let mut app = App::default().standalone(true);
    app.tag = Some("v1.5.1".into());
    app.doc = Document::from_release("1.5.0".into(), &release);
    let opened = attach_recorder(&mut app);

    let (screen, _) = draw(&mut app, 6, 14);
    assert!(!screen.contains("#362"), "{screen}");
    assert!(
        !app.hits
            .iter()
            .any(|(_, hit)| matches!(hit, super::Hit::Link(_)))
    );
    for idx in 0u16..(6 * 6) {
        assert!(!app.event(&click(idx % 6, idx / 6)));
    }
    assert!(opened.borrow().is_empty(), "{:?}", opened.borrow());
}

#[test]
fn changelog_link_plain_scrolled_beside_and_key_g() {
    let mut app = super::demo_offer();
    let opened = attach_recorder(&mut app);
    let want = "https://github.com/combinaut/ai-agent-orchestration/releases/tag/v1.4.0";

    let (wide, buf) = draw(&mut app, 80, 22);
    assert!(!wide.contains("g GitHub"), "{wide}");
    let (col, row) = locate(&wide, "See changelog");
    assert_eq!(buf[(col, row)].fg, theme::accent());
    assert!(buf[(col, row)].modifier.contains(Modifier::UNDERLINED));
    assert!(!app.event(&click(col, row)));
    assert!(!app.event(&click(col + 13, row)));
    assert!(!app.event(&click(col, row.saturating_sub(1))));
    assert!(!app.event(&Event::Key(Key::Char('g').into())));

    assert_scrolled_changelog(&mut app, col, row);
    assert_eq!(*opened.borrow(), vec![want, want, want]);
    assert_picker_blocks_g(&mut app, &opened);
}

fn assert_scrolled_changelog(app: &mut App, stale_col: u16, stale_row: u16) {
    let (top, _) = draw(app, 60, 12);
    assert!(!top.contains("See changelog") && !app.event(&click(stale_col, stale_row)));
    for _ in 0..30 {
        assert!(!app.event(&Event::Key(Key::Down.into())));
    }
    let (bottom, _) = draw(app, 60, 12);
    let (scol, srow) = locate(&bottom, "See changelog");
    assert!(!app.event(&click(scol, srow)));
}

fn assert_picker_blocks_g(app: &mut App, opened: &Rc<RefCell<Vec<String>>>) {
    opened.borrow_mut().clear();
    for key in [Key::Char('r'), Key::Char('t'), Key::Char('g')] {
        assert!(!app.event(&Event::Key(key.into())));
    }
    assert!(opened.borrow().is_empty());
}

#[test]
fn foreign_links_are_refused_and_open_failure_shows_status() {
    let body = "\
### Fixed

* **x:** foreign ([#99](https://evil.example/combinaut/ai-agent-orchestration/issues/99))
* **y:** other repo ([#98](https://github.com/other/repo/issues/98))
* **z:** plain http ([#97](http://github.com/combinaut/ai-agent-orchestration/issues/97))
* **ok:** valid ([#362](https://github.com/combinaut/ai-agent-orchestration/issues/362))";
    let release = Release::from_raw("v1.5.1".into(), Some(body.into()));
    let mut app = App::default().standalone(true);
    app.tag = Some("v1.5.1".into());
    app.doc = Document::from_release("1.5.0".into(), &release);
    let opened = attach_recorder(&mut app);

    let (screen, buf) = draw(&mut app, 80, 14);
    for label in ["#99", "#98", "#97"] {
        let (col, row) = locate(&screen, label);
        assert!(!buf[(col, row)].modifier.contains(Modifier::UNDERLINED));
        assert!(!app.event(&click(col, row)));
    }
    app.open_link("https://evil.example/combinaut/ai-agent-orchestration/issues/99");
    assert!(opened.borrow().is_empty());
    let (blocked, _) = draw(&mut app, 80, 14);
    assert!(blocked.contains("Blocked link"), "{blocked}");

    app.set_opener(|_| Err("Could not open link in browser.".into()));
    let (col, row) = locate(&blocked, "#362");
    assert!(!app.event(&click(col, row)));
    let (failed, _) = draw(&mut app, 80, 14);
    assert!(
        failed.contains("Could not open link in browser."),
        "{failed}"
    );
}
