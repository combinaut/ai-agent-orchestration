use super::*;

#[test]
fn marker_follows_search_rows_and_returns_on_escape() {
    let (mut app, _home) = setup(Page::Models);
    type_text(&mut app, "/status");
    app.event(&key(Key::Enter));
    select_result(&mut app, "statusline.blocks");
    assert_eq!(marker(&mut app).as_deref(), Some("▸ Status line"));
    select_result(&mut app, "user_todo.status_dir");
    assert_eq!(marker(&mut app).as_deref(), Some("▸ Advanced"));
    app.event(&key(Key::Esc));
    assert_eq!(marker(&mut app).as_deref(), Some("▸ Models"));
    type_text(&mut app, "/no-matching-setting-here");
    assert_eq!(marker(&mut app), None);
}

fn select_result(app: &mut App, setting: &str) {
    let index = app
        .visible()
        .iter()
        .position(|r| r.setting.key == setting)
        .unwrap();
    let current = app.index;
    let direction = if index < current { Key::Up } else { Key::Down };
    for _ in 0..index.abs_diff(current) {
        app.event(&key(direction));
    }
}

fn marker(app: &mut App) -> Option<String> {
    picture(app, 94, 28)
        .lines()
        .filter_map(|line| line.split_once('│'))
        .find_map(|(nav, _)| nav.starts_with(" ▸").then(|| nav.trim().into()))
}

#[test]
fn search_value_fits_one_row_and_keeps_its_open_marker() {
    let (mut app, _home) = setup(Page::Models);
    type_text(&mut app, "/statusline.blocks");
    app.event(&key(Key::Enter));
    for width in [44, 80, 94, 120] {
        let screen = picture(&mut app, width, 28);
        let row = screen
            .lines()
            .find(|line| line.contains("▸ statusline.blocks"))
            .unwrap();
        assert!(row.ends_with(" >"), "{screen}");
        assert_eq!(row_hit(&app, 0).height, 1, "{screen}");
        assert_eq!(row.contains('…'), width < 120, "{screen}");
    }
    app.event(&key(Key::Enter));
    let full = picture(&mut app, 94, 28);
    assert!(
        full.contains("Worktree") && full.contains("AI usage"),
        "{full}"
    );
}

#[test]
fn long_keys_have_a_separator() {
    let (mut app, _home) = setup(Page::Models);
    type_text(&mut app, "/effort");
    let screen = picture(&mut app, 80, 24);
    assert!(
        screen.contains("models.codex_worker_reasoning_effort "),
        "{screen}"
    );
}

#[test]
fn since_accepts_only_calendar_dates_or_empty() {
    let (mut app, _home) = setup(Page::SourceControl);
    let row = app
        .visible()
        .into_iter()
        .find(|r| r.setting.key == "pr.since")
        .unwrap();
    for value in [
        "yesterday",
        "2026-13-45",
        "2026-02-30",
        "2026-1-1",
        "2026-01-01T00:00:00",
    ] {
        assert!(
            app.draft
                .stage(row.setting, value)
                .unwrap_err()
                .to_string()
                .contains("YYYY-MM-DD")
        );
    }
    app.draft.stage(row.setting, "2024-02-29").unwrap();
    app.draft.stage(row.setting, "").unwrap();
}

#[test]
fn update_panel_help_names_setup() {
    assert!(
        super::super::help::help("herdr.update_popup")
            .1
            .contains("orch setup")
    );
}

#[test]
fn remote_popup_follows_the_feature() {
    let rows = super::super::catalog::rows();
    let remote = rows.iter().find(|r| r.setting.key == "herdr.remote_popup");
    assert_eq!(remote.is_some(), cfg!(feature = "remote"));
    if let Some(row) = remote {
        assert!(row.page == super::super::Page::Panels);
        assert!(row.name.contains("prefix+shift+m"));
        assert_eq!(row.setting.default, "1");
    }
}
