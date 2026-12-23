use super::*;

#[test]
fn sidebar_popup_widths() {
    let (mut app, _home) = setup(Tab::Sidebar);
    for width in [44, 80, 120, 200] {
        let screen = picture(&mut app, width, 14);
        let rule = format!(" {}", "─".repeat(usize::from(width - 2)));
        assert_eq!(
            screen.lines().nth(2),
            Some(rule.as_str()),
            "{width} columns"
        );
        insta::assert_snapshot!(format!("sidebar_{width}"), screen);
    }
}

#[test]
fn narrow_tabs_scroll_by_whole_labels() {
    let (mut app, _home) = setup(Tab::StatusLine);
    for (tab, title) in TABS {
        app.visit(tab);
        let screen = picture(&mut app, 50, 20);
        let bar = screen.lines().nth(1).unwrap().trim();
        assert!(bar.contains(title));
        assert!(
            bar.split("  ")
                .all(|s| TABS.iter().any(|(_, name)| *name == s))
        );
    }
}

#[test]
fn popup_frame_has_balanced_edges_and_bottom_keys() {
    let (mut app, _home) = setup(Tab::Panels);
    let mut terminal = Terminal::new(TestBackend::new(100, 26)).unwrap();
    for (tab, name) in TABS {
        app.visit(tab);
        terminal.draw(|f| app.draw(f)).unwrap();
        let cells = terminal.backend().buffer();
        let rule = format!(" {} ", "─".repeat(98));
        let line = |y| (0..100).map(|x| cells[(x, y)].symbol()).collect::<String>();
        assert_eq!(line(0), " ".repeat(100), "{name}");
        assert!(line(1).starts_with(" Sidebar"), "{name}");
        assert_eq!(line(2), rule, "{name}");
        assert_eq!(line(23), rule, "{name}");
        assert!(line(24).contains(" · "), "{name}");
        assert!(!line(24).starts_with("  "), "{name}");
        assert_eq!(line(25), " ".repeat(100), "{name}");
        let edges = [(98, 1), (1, 24), (98, 24)];
        assert_eq!(
            edges.map(|point| Some(cells[point].bg)),
            [crate::tui::theme::FOOTER.bg; 3],
            "{name}"
        );
    }
}

#[test]
fn selection_starts_at_the_first_visible_character() {
    let (mut app, _home) = setup(Tab::Panels);
    let mut terminal = Terminal::new(TestBackend::new(100, 26)).unwrap();
    for tab in [
        Tab::Panels,
        Tab::StatusLine,
        Tab::Models,
        Tab::SourceControl,
        Tab::Advanced,
        Tab::Doctor,
    ] {
        app.visit(tab);
        terminal.draw(|f| app.draw(f)).unwrap();
        let row = terminal
            .backend()
            .buffer()
            .content
            .chunks(100)
            .find(|row| {
                row.iter()
                    .any(|c| Some(c.bg) == crate::tui::theme::SELECTED.bg)
            })
            .unwrap();
        let first = row
            .iter()
            .position(|c| !c.symbol().trim().is_empty())
            .unwrap();
        assert_eq!(first, 1);
        assert_eq!(Some(row[first].bg), crate::tui::theme::SELECTED.bg);
        assert_eq!(row[first - 1].bg, ratatui::style::Color::Reset);
    }
}

#[test]
fn narrow_frame_keeps_apply_above_wrapped_keys() {
    let (mut app, _home) = setup(Tab::Panels);
    type_text(&mut app, " ");
    app.visit(Tab::SourceControl);
    let frame = picture(&mut app, 36, 10);
    let lines = frame.lines().collect::<Vec<_>>();
    assert!(
        lines[5].contains("1 change not applied · a Apply"),
        "{frame}"
    );
    assert_eq!(lines[6].trim(), "─".repeat(34));
    assert!(lines[7].contains("Enter edit"), "{frame}");
    assert!(lines[8].contains("/ filter"), "{frame}");
}
