use super::*;

mod update_scroll;

#[test]
fn update_key_works_from_list() {
    let (mut app, _home) = setup(Page::Update);
    app.update = crate::tui::update::demo_offer();
    app.side = Side::List;
    assert!(picture(&mut app, 100, 25).contains("Update now"));
    type_text(&mut app, "u");
    let screen = picture(&mut app, 100, 25);
    assert!(screen.contains("Getting release... done"), "{screen}");
}

#[test]
fn open_settings_file_key_works_from_list() {
    let (mut app, _home) = setup(Page::Advanced);
    app.side = Side::List;
    assert!(picture(&mut app, 100, 25).contains("Open · o"));
    type_text(&mut app, "o");
    assert!(app.open_editor);
}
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
fn sidebar_options_have_one_page_each() {
    let expected = [
        (Page::Order, &["bands"][..]),
        (
            Page::Rows,
            &["label", "icons", "headers", "gap", "trim"][..],
        ),
        (
            Page::Marks,
            &[
                "marks",
                "animate",
                "hold_done",
                "hold_question",
                "grace",
                "fresh",
                "stale",
            ][..],
        ),
        (
            Page::Theme,
            &["palette", "theme", "path", "branch", "extras"][..],
        ),
    ];
    for (page, keys) in expected {
        assert_eq!(
            catalog::sidebar::options(page)
                .map(|row| row.key)
                .collect::<Vec<_>>(),
            keys
        );
    }
    let count: usize = expected.iter().map(|(_, keys)| keys.len()).sum();
    assert_eq!(count, catalog::sidebar::DISPLAY.len());
}

#[test]
fn page_screens() {
    let (mut app, _home) = super::sidebar::popup();
    app.status_values = crate::external::statusline::Preview::sample(true);
    app.store = crate::test_store(std::path::Path::new("~/.claude/orchestration.toml"), true);
    let names = [
        "order",
        "rows",
        "marks",
        "theme",
        "status",
        "Panels",
        "Models",
        "Source_control",
        "Doctor",
        "Update",
        "Advanced",
    ];
    for (page, name) in PAGES.map(|(page, _)| page).into_iter().zip(names) {
        app.visit(page);
        insta::assert_snapshot!(name, picture(&mut app, 94, 28));
    }
}

#[test]
fn notification_retry_is_separate_from_unsaved_edits() {
    let (mut app, _home) = setup(Page::Panels);
    app.draft.pending.push("herdr.todo_popup");
    assert!(!picture(&mut app, 100, 36).contains("not applied"));
    type_text(&mut app, " ");
    let screen = picture(&mut app, 100, 36);
    assert!(screen.contains("1 change not applied"));
    assert!(screen.contains("Coordinator notification pending"));
}

#[test]
fn panel_help_has_a_blank_row_at_popup_height() {
    let (mut app, _home) = setup(Page::Panels);
    for width in [94, 44] {
        let screen = picture(&mut app, width, 28);
        let mut rows = screen
            .lines()
            .skip_while(|row| !row.contains("new version"));
        assert!(rows.next().is_some(), "{screen}");
        let blank = rows.next().unwrap().rsplit('│').next().unwrap();
        assert!(blank.trim().is_empty(), "{screen}");
        assert!(
            rows.next().unwrap().contains("herdr.todo_popup"),
            "{screen}"
        );
        assert!(
            rows.next().unwrap().contains("Enables the keyboard"),
            "{screen}"
        );
    }
}

#[test]
fn escape_backs_out_of_search_and_closes_the_popup() {
    let (mut app, _home) = setup(Page::Panels);
    type_text(&mut app, "/quota");
    assert_eq!(app.query.as_ref().unwrap().value(), "quota");
    burst(&mut app, &[key(Key::Enter), key(Key::Esc)]);
    assert!(app.query.is_none());
    assert!(matches!(app.focus, Focus::Browse));
    for side in [Side::List, Side::Page] {
        app.side = side;
        type_text(&mut app, "qQ");
        assert!(!app.finished());
    }
    app.event(&key(Key::Esc));
    assert!(app.finished());
}

#[test]
fn escape_leaves_the_field_first_and_closes_the_popup_second() {
    let (mut app, _home) = setup(Page::SourceControl);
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
fn change_count_tracks_only_distinct_values() {
    let (mut app, _home) = setup(Page::Advanced);
    app.stage(app.current().unwrap(), "01800").unwrap();
    assert!(!picture(&mut app, 100, 20).contains("not applied"));
    app.visit(Page::Panels);
    type_text(&mut app, " ");
    assert!(picture(&mut app, 100, 20).contains("1 change not applied"));
    app.event(&key(Key::Down));
    type_text(&mut app, " ");
    assert!(picture(&mut app, 100, 20).contains("2 changes not applied"));
    type_text(&mut app, "r");
    app.event(&key(Key::Up));
    type_text(&mut app, " ");
    assert!(!picture(&mut app, 100, 20).contains("not applied"));
}

#[test]
fn apply_saves_from_every_page() {
    for (page, name) in PAGES {
        let (mut app, _home) = setup(Page::Panels);
        let feed = super::writes::monitor(&app);
        type_text(&mut app, " ");
        app.visit(page);
        type_text(&mut app, "a");
        assert!(feed.is_file(), "{name}: {}", app.notice);
        assert!(app.draft.edits.is_empty());
        assert!(!picture(&mut app, 100, 20).contains("not applied"));
    }
}
