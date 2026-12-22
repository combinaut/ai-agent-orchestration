use super::*;
#[test]
fn every_global_setting_has_one_row_and_help() {
    let rows = catalog::rows();
    for s in crate::domain::settings::settings().filter(|s| s.global()) {
        assert_eq!(
            rows.iter().filter(|r| r.setting.key == s.key).count(),
            1,
            "{}",
            s.key
        );
        assert_ne!(help::help(s.key), ("", ""));
    }
}

#[test]
fn tab_screens() {
    let (mut app, _home) = setup(Tab::StatusLine);
    app.status_values = crate::external::statusline::Preview::sample(true);
    app.store = crate::test_store(std::path::Path::new("~/.claude/orchestration.toml"), true);
    for (tab, title) in TABS {
        app.visit(tab);
        insta::assert_snapshot!(title.replace(' ', "_"), picture(&mut app, 100, 26));
    }
}

#[test]
fn native_tabs_wrap_in_both_directions() {
    let (mut app, _home) = setup(Tab::Sidebar);
    app.event(&key(Key::Left));
    assert!(app.tab == Tab::Advanced);
    app.event(&key(Key::Right));
    assert!(app.tab == Tab::Sidebar);
    assert_eq!(
        TABS.map(|(_, name)| name),
        [
            "Sidebar",
            "Status line",
            "Panels",
            "Models",
            "Source control",
            "Doctor",
            "Update",
            "Advanced"
        ]
    );
}

#[test]
fn notification_retry_is_separate_from_unsaved_edits() {
    let (mut app, _home) = setup(Tab::Panels);
    app.draft.pending.push("herdr.todo_popup");
    assert!(!picture(&mut app, 100, 26).contains("not applied"));
    type_text(&mut app, " ");
    let screen = picture(&mut app, 100, 26);
    assert!(screen.contains("1 change not applied"));
    assert!(screen.contains("Coordinator notification pending"));
}

#[test]
fn escape_backs_out_of_search_and_q_closes_the_list() {
    let (mut app, _home) = setup(Tab::Panels);
    type_text(&mut app, "/todo");
    burst(&mut app, &[key(Key::Enter), key(Key::Esc)]);
    assert!(app.query.is_none());
    assert!(matches!(app.focus, Focus::Browse));
    type_text(&mut app, "q");
    assert!(app.finished());
}

#[test]
fn escape_leaves_the_field_first_and_closes_the_popup_second() {
    let (mut app, _home) = setup(Tab::SourceControl);
    let original = "[pr]\nauthor = 'me'\n";
    std::fs::write(app.store.path(), original).unwrap();
    burst(
        &mut app,
        &[key(Key::Enter), key(Key::Char('x')), key(Key::Esc)],
    );
    assert!(matches!(app.focus, Focus::Browse));
    assert!(app.draft.edits.is_empty());
    assert_eq!(std::fs::read_to_string(app.store.path()).unwrap(), original);
    app.event(&key(Key::Esc));
    assert!(app.finished());
}

#[test]
fn narrow_tabs_scroll_by_whole_labels() {
    let (mut app, _home) = setup(Tab::StatusLine);
    for (tab, title) in TABS {
        app.visit(tab);
        let screen = picture(&mut app, 50, 20);
        let bar = screen.lines().next().unwrap().trim();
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
        assert_eq!(line(1), rule, "{name}");
        assert_eq!(line(24), rule, "{name}");
        assert!(line(25).contains(" · "), "{name}");
        assert_eq!(cells[(1, 25)].bg, cells[(98, 25)].bg, "{name}");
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
        assert_eq!(first, 2);
        assert_eq!(Some(row[first].bg), crate::tui::theme::SELECTED.bg);
        assert_eq!(row[first - 1].bg, ratatui::style::Color::Reset);
    }
}

#[test]
fn change_count_tracks_only_distinct_values() {
    let (mut app, _home) = setup(Tab::Advanced);
    app.stage(app.current().unwrap(), "01800").unwrap();
    assert!(!picture(&mut app, 100, 20).contains("not applied"));
    app.visit(Tab::Panels);
    type_text(&mut app, " ");
    assert!(picture(&mut app, 100, 20).contains("1 change not applied · a Apply"));
    app.event(&key(Key::Down));
    type_text(&mut app, " ");
    assert!(picture(&mut app, 100, 20).contains("2 changes not applied · a Apply"));
    type_text(&mut app, "r");
    app.event(&key(Key::Up));
    type_text(&mut app, " ");
    assert!(!picture(&mut app, 100, 20).contains("not applied"));
}

#[test]
fn apply_saves_from_every_tab() {
    for (tab, name) in TABS {
        let (mut app, _home) = setup(Tab::Panels);
        let feed = super::writes::monitor(&app);
        type_text(&mut app, " ");
        app.visit(tab);
        type_text(&mut app, "a");
        assert!(feed.is_file(), "{name}: {}", app.notice);
        assert!(app.draft.edits.is_empty());
        assert!(!picture(&mut app, 100, 20).contains("not applied"));
    }
}

#[test]
fn narrow_frame_keeps_apply_above_wrapped_keys() {
    let (mut app, _home) = setup(Tab::Panels);
    type_text(&mut app, " ");
    app.visit(Tab::Advanced);
    let frame = picture(&mut app, 36, 10);
    let lines = frame.lines().collect::<Vec<_>>();
    assert!(
        lines[6].contains("1 change not applied · a Apply"),
        "{frame}"
    );
    assert_eq!(lines[7].trim(), "─".repeat(34));
    assert!(lines[8].contains("←→ tab"));
    assert_ne!(lines[9], "");
}
