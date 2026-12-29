use super::*;

fn wheel(kind: MouseEventKind) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column: 30,
        row: 5,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn mouse_wheel_scrolls_visible_update_tab_and_ignores_hidden_compact_list() {
    let (mut app, _home) = setup(Page::Update);
    app.update = crate::tui::update::demo_offer();
    let before = picture(&mut app, 94, 16);
    assert!(
        before.contains("↓ more") && !before.contains("↑ earlier"),
        "{before}"
    );
    app.event(&wheel(MouseEventKind::ScrollDown));
    let down = picture(&mut app, 94, 16);
    assert!(down.contains("↑ earlier"), "{down}");
    app.event(&wheel(MouseEventKind::ScrollUp));
    let back = picture(&mut app, 94, 16);
    assert!(!back.contains("↑ earlier"), "{back}");

    app.side = Side::List;
    picture(&mut app, 50, 16);
    app.event(&wheel(MouseEventKind::ScrollDown));
    app.side = Side::Page;
    let opened = picture(&mut app, 50, 16);
    assert!(!opened.contains("↑ earlier"), "{opened}");
}

fn click_label(app: &mut App, screen: &str, needle: &str) {
    use unicode_width::UnicodeWidthStr;
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(needle))
        .unwrap_or_else(|| panic!("missing {needle:?} in:\n{screen}"));
    let col = u16::try_from(line[..line.find(needle).unwrap()].width()).unwrap();
    app.event(&Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: col,
        row: u16::try_from(row).unwrap(),
        modifiers: KeyModifiers::NONE,
    }));
}

#[test]
fn settings_update_tab_opens_pr_links_and_github_release() {
    use std::{cell::RefCell, rc::Rc};

    let (mut app, _home) = setup(Page::Update);
    app.update = crate::tui::update::demo_offer();
    app.update.tab_mode();
    let opened = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&opened);
    app.update.set_opener(move |url| {
        log.borrow_mut().push(url.to_owned());
        Ok(())
    });

    let screen = picture(&mut app, 94, 24);
    assert!(!screen.contains("g GitHub"), "{screen}");
    click_label(&mut app, &screen, "#352");
    for _ in 0..20 {
        app.event(&wheel(MouseEventKind::ScrollDown));
    }
    let scrolled = picture(&mut app, 94, 24);
    click_label(&mut app, &scrolled, "See changelog");
    type_text(&mut app, "g");
    assert!(!app.finished());
    assert_eq!(
        *opened.borrow(),
        vec![
            "https://github.com/combinaut/ai-agent-orchestration/issues/352",
            "https://github.com/combinaut/ai-agent-orchestration/releases/tag/v1.4.0",
            "https://github.com/combinaut/ai-agent-orchestration/releases/tag/v1.4.0",
        ]
    );
}
