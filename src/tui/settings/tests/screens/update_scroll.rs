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
