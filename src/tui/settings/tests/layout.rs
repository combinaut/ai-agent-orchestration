use super::*;

#[test]
fn tabs_at_supported_widths() {
    let (mut app, _home) = super::sidebar_tab::popup();
    for width in [44, 80, 120, 200] {
        app.visit(Tab::Panels);
        insta::assert_snapshot!(format!("panels_{width}"), picture(&mut app, width, 18));
        app.visit(Tab::Appearance);
        insta::assert_snapshot!(format!("appearance_{width}"), picture(&mut app, width, 39));
    }
}

#[test]
fn narrow_tabs_scroll_by_whole_labels() {
    let (mut app, _home) = setup(Tab::Appearance);
    for (tab, title) in TABS {
        app.visit(tab);
        let screen = picture(&mut app, 50, 20);
        let bar = screen.lines().nth(1).unwrap().trim();
        assert!(bar.contains(&title.to_lowercase()));
        assert!(
            bar.split("  ")
                .all(|s| TABS.iter().any(|(_, name)| name.eq_ignore_ascii_case(s)))
        );
    }
}

#[test]
fn popup_frame_has_balanced_edges_and_plain_keys() {
    let (mut app, _home) = setup(Tab::Panels);
    let mut terminal = Terminal::new(TestBackend::new(100, 26)).unwrap();
    for (tab, name) in TABS {
        app.visit(tab);
        terminal.draw(|f| app.draw(f)).unwrap();
        let cells = terminal.backend().buffer();
        let rule = format!(" {} ", "─".repeat(98));
        let line = |y| (0..100).map(|x| cells[(x, y)].symbol()).collect::<String>();
        assert_eq!(line(0), " ".repeat(100), "{name}");
        assert!(line(1).starts_with("  appearance"), "{name}");
        assert_eq!(line(2), rule, "{name}");
        assert!(line(24).contains("[ a apply ]  [ esc close ]"), "{name}");
        assert_eq!(line(25), " ".repeat(100), "{name}");
        assert_eq!(cells[(98, 1)].bg, ratatui::style::Color::Reset);
        assert_eq!(cells[(1, 23)].bg, ratatui::style::Color::Reset);
    }
}

#[test]
fn selection_covers_the_row_with_the_accent() {
    let (mut app, _home) = setup(Tab::Panels);
    let mut terminal = Terminal::new(TestBackend::new(100, 26)).unwrap();
    for tab in [Tab::Panels, Tab::Models, Tab::SourceControl, Tab::Advanced] {
        app.visit(tab);
        terminal.draw(|f| app.draw(f)).unwrap();
        let row = terminal
            .backend()
            .buffer()
            .content
            .chunks(100)
            .find(|row| row[1].symbol() == "▸")
            .unwrap();
        assert_eq!(row[0].bg, ratatui::style::Color::Reset);
        assert!(
            row[1..99]
                .iter()
                .all(|cell| cell.bg == crate::tui::theme::accent())
        );
        assert_eq!(row[99].bg, ratatui::style::Color::Reset);
    }
}

#[test]
fn narrow_frame_keeps_apply_below_wrapped_keys() {
    let (mut app, _home) = setup(Tab::Panels);
    type_text(&mut app, " ");
    app.visit(Tab::SourceControl);
    let frame = picture(&mut app, 36, 10);
    assert!(frame.contains("1 change not applied"), "{frame}");
    assert!(frame.contains("↵ edit  u default  / filter"), "{frame}");
    assert!(frame.contains("[ a apply ]  [ esc close ]"), "{frame}");
}
