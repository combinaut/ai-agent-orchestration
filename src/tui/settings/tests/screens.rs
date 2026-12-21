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
    app.store = crate::test_store(std::path::Path::new("~/.claude/orchestration.toml"), true);
    for (tab, title) in TABS {
        app.visit(tab);
        insta::assert_snapshot!(title.replace(' ', "_"), picture(&mut app, 100, 26));
    }
}

#[test]
fn native_tabs_wrap_in_both_directions() {
    let (mut app, _home) = setup(Tab::StatusLine);
    app.event(&key(Key::Left));
    assert!(app.tab == Tab::Advanced);
    app.event(&key(Key::Right));
    assert!(app.tab == Tab::StatusLine);
    assert_eq!(
        TABS.map(|(_, name)| name),
        [
            "Status line",
            "Panels",
            "Models",
            "Source control",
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
