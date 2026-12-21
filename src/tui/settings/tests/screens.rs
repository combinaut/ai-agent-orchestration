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
