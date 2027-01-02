use super::*;

#[test]
fn popup_at_supported_widths() {
    let (mut app, _home) = super::sidebar::popup();
    for width in [44, 80, 94, 120] {
        app.side = Side::List;
        let screen = picture(&mut app, width, 28);
        assert_eq!(screen.matches(&crate::domain::display_version()).count(), 1);
        let plain = format!("orch {}", crate::domain::update::CURRENT);
        let actual = crate::domain::display_version();
        let normal = screen.replace(&actual, &format!("{plain:>width$}", width = actual.len()));
        insta::assert_snapshot!(format!("popup_{width}"), normal);
    }
}

#[test]
fn narrow_list_and_page_take_turns() {
    let (mut app, _home) = super::sidebar::popup();
    app.side = Side::List;
    assert!(!picture(&mut app, 44, 28).contains("Architect::Demo"));
    app.event(&key(Key::Right));
    let page = picture(&mut app, 44, 28);
    assert!(page.contains("Architect::Demo"));
    assert!(page.contains(&crate::domain::display_version()) && page.contains("esc close"));
    assert!(!page.contains("Theme & tab bar"));
    insta::assert_snapshot!("narrow_page", page);
    app.event(&click(MouseButton::Left, 41, 0));
    assert!(picture(&mut app, 44, 28).contains("Theme & tab bar"));
}

#[test]
fn navigation_keys_move_only_the_focused_side() {
    let (mut app, _home) = super::sidebar::popup();
    app.side = Side::List;
    app.event(&key(Key::Down));
    assert!(app.page == Page::Rows);
    assert!(picture(&mut app, 94, 28).contains("Row label"));
    burst(&mut app, &[key(Key::Enter), key(Key::Down)]);
    assert!(app.page == Page::Rows && app.side == Side::Page);
    assert!(picture(&mut app, 94, 28).contains("▸ Vendor icons"));
    burst(&mut app, &[key(Key::Left), key(Key::Down), key(Key::Tab)]);
    assert!(app.page == Page::Marks && app.side == Side::Page);
    app.event(&key(Key::BackTab));
    assert!(app.side == Side::List);
}

#[test]
fn navigation_names_and_hierarchy_stay_in_place_when_the_marker_moves() {
    let (mut app, _home) = super::sidebar::popup();
    for width in [44, 94] {
        app.visit(Page::Order);
        app.side = Side::List;
        let mut terminal = Terminal::new(TestBackend::new(width, 28)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let before = terminal.backend().buffer().clone();
        app.event(&key(Key::Down));
        terminal.draw(|f| app.draw(f)).unwrap();
        assert_name_alignment(&before, terminal.backend().buffer());
    }
}

fn assert_name_alignment(before: &ratatui::buffer::Buffer, after: &ratatui::buffer::Buffer) {
    for (y, x, initial) in [(0, 3, "S"), (1, 5, "O"), (2, 5, "R"), (5, 3, "S")] {
        assert_eq!(before[(x, y)].symbol(), initial);
        assert!((2..22).all(|column| before[(column, y)].symbol() == after[(column, y)].symbol()));
    }
    assert_eq!(
        (before[(1, 1)].symbol(), after[(1, 1)].symbol()),
        ("▸", " ")
    );
    assert_eq!(
        (before[(1, 2)].symbol(), after[(1, 2)].symbol()),
        (" ", "▸")
    );
    assert_ne!(before[(0, 1)].bg, after[(0, 1)].bg);
    assert_ne!(before[(21, 2)].bg, after[(21, 2)].bg);
}

#[test]
fn click_selects_each_side() {
    let (mut app, _home) = super::sidebar::popup();
    picture(&mut app, 94, 28);
    let nav = app
        .hits
        .iter()
        .find_map(|&(rect, hit)| matches!(hit, Hit::Page(Page::Panels, false)).then_some(rect))
        .unwrap();
    app.event(&click(MouseButton::Left, nav.x, nav.y));
    assert!(app.page == Page::Panels && app.side == Side::List);
    picture(&mut app, 94, 28);
    let row = row_hit(&app, 1);
    app.event(&click(MouseButton::Left, row.x, row.y));
    assert!(app.side == Side::Page && app.index == 1);
    assert!(app.draft.edits.is_empty());
    assert!(!app.hits.iter().any(|(_, hit)| matches!(hit, Hit::Apply)));
    app.event(&key(Key::Char('a')));
    assert_eq!(app.notice, "");
    picture(&mut app, 94, 28);
    click_footer(&mut app, Hit::Close);
    assert!(app.finished());
}

#[test]
fn compact_click_opens_a_page_and_escape_shows_pending_confirmation() {
    let (mut app, _home) = setup(Page::Panels);
    app.side = Side::List;
    picture(&mut app, 44, 28);
    let nav = app
        .hits
        .iter()
        .find_map(|&(rect, hit)| matches!(hit, Hit::Page(Page::Panels, true)).then_some(rect))
        .unwrap();
    app.event(&click(MouseButton::Left, nav.x, nav.y));
    assert!(app.side == Side::Page);
    type_text(&mut app, " ");
    burst(&mut app, &[key(Key::Left), key(Key::Esc)]);
    assert!(matches!(app.focus, Focus::Close));
    assert!(picture(&mut app, 44, 28).contains("Apply changes before closing?"));
    app.event(&key(Key::Esc));
    assert!(!app.finished());
    assert_eq!(app.changes(), 1);
}

#[test]
fn accent_moves_to_the_focused_side() {
    let (mut app, _home) = setup(Page::Panels);
    let mut terminal = Terminal::new(TestBackend::new(94, 28)).unwrap();
    for side in [Side::List, Side::Page] {
        app.side = side;
        terminal.draw(|f| app.draw(f)).unwrap();
        let cells = terminal.backend().buffer();
        let accent = crate::tui::theme::accent();
        assert!(
            [0, 21]
                .into_iter()
                .all(|x| (cells[(x, 6)].bg == accent) == (side == Side::List))
        );
        assert!(
            [23, 93]
                .into_iter()
                .all(|x| (cells[(x, 3)].bg == accent) == (side == Side::Page))
        );
        assert_eq!(cells[(0, 0)].symbol(), " ");
        assert!(picture(&mut app, 94, 28).contains("esc close"));
    }
}

#[test]
fn longest_pages_scroll_without_losing_settings() {
    let (mut app, _home) = setup(Page::Models);
    let first = picture(&mut app, 94, 28);
    assert!(first.contains("enabled"));
    for _ in app.visible() {
        app.event(&key(Key::Down));
    }
    let last = row_hit_after_draw(&mut app);
    assert!(last.y <= 18);
    assert!(
        app.current()
            .is_some_and(|row| row.setting.key == "models.cursor_smart")
    );
}

fn row_hit_after_draw(app: &mut App) -> Rect {
    picture(app, 94, 28);
    row_hit(app, app.index)
}

fn click_footer(app: &mut App, action: Hit) {
    let rect = app
        .hits
        .iter()
        .find_map(|&(rect, hit)| match (action, hit) {
            (Hit::Apply, Hit::Apply) | (Hit::Close, Hit::Close) => Some(rect),
            _ => None,
        })
        .unwrap();
    app.event(&click(MouseButton::Left, rect.x, rect.y));
}

#[test]
fn running_version_separates_the_split_from_key_hints() {
    let (mut app, _home) = setup(Page::Models);
    let screen = picture(&mut app, 94, 28);
    let lines: Vec<_> = screen.lines().collect();
    let hints = lines
        .iter()
        .position(|line| line.contains("Enter edit"))
        .unwrap();
    assert!(lines[hints - 2].contains('│'));
    assert_eq!(lines[hints - 1].trim(), crate::domain::display_version());
    let short = picture(&mut app, 94, 6);
    let lines: Vec<_> = short.lines().collect();
    let hints = lines
        .iter()
        .position(|line| line.contains("Enter edit"))
        .unwrap();
    assert_eq!(lines[hints - 1].trim(), crate::domain::display_version());
}
