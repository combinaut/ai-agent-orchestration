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

fn offered(side: Side) -> (App, tempfile::TempDir) {
    let (mut app, home) = setup(Page::Update);
    app.update = crate::tui::update::demo_offer();
    app.side = side;
    (app, home)
}

fn footer(app: &mut App, width: u16, expected: &str) -> String {
    let screen = picture(app, width, 28);
    let row = screen.lines().last().unwrap();
    assert_eq!(row.trim(), expected, "{screen}");
    let left = (usize::from(width) - expected.len()) / 2;
    assert_eq!(row.len() - row.trim_start().len(), left, "{screen}");
    assert_eq!(
        screen.matches("u Update now").count(),
        usize::from(expected.contains("Update now")),
        "{screen}"
    );
    screen
}

#[test]
fn update_footer_works_from_both_sides() {
    for (side, mouse) in [
        (Side::List, true),
        (Side::Page, true),
        (Side::List, false),
        (Side::Page, false),
    ] {
        let (mut app, _home) = offered(side);
        let screen = footer(&mut app, 94, "u Update now    esc close");
        if mouse {
            click_label(&mut app, &screen, "u Update now");
            assert!(app.side == Side::Page);
        } else {
            type_text(&mut app, "u");
        }
        let done = footer(&mut app, 94, "esc close");
        assert!(done.contains("Getting release... done"), "{done}");
    }
}

#[test]
fn update_footer_keeps_pending_actions_on_one_row() {
    let (mut app, _home) = offered(Side::Page);
    let feed = super::super::writes::monitor(&app);
    app.draft.pending.push("herdr.todo_popup");
    footer(&mut app, 44, "u Update now    a retry    esc close");
    app.visit(Page::Panels);
    type_text(&mut app, " ");
    app.visit(Page::Update);
    footer(&mut app, 38, "u Update now    a apply    esc close");
    footer(&mut app, 34, "u Update    a apply    esc close");
    footer(&mut app, 32, "u Update    a    esc close");
    footer(&mut app, 15, "u    a    esc");
    footer(&mut app, 12, "u a esc");
    let screen = footer(&mut app, 24, "u    a    esc close");
    click_label(&mut app, &screen, "a    esc");
    assert!(app.draft.edits.is_empty());
    assert!(feed.exists());
}

#[test]
fn no_offer_has_only_close() {
    let (mut app, _home) = setup(Page::Update);
    let screen = footer(&mut app, 94, "esc close");
    click_label(&mut app, &screen, "esc close");
    assert!(app.finished());
}

#[test]
fn update_offer_is_hidden_on_other_pages_and_in_search() {
    let (mut app, _home) = offered(Side::List);
    app.visit(Page::Panels);
    footer(&mut app, 94, "esc close");
    app.visit(Page::Update);
    type_text(&mut app, "/quota");
    app.event(&key(Key::Enter));
    footer(&mut app, 94, "esc close");
}
