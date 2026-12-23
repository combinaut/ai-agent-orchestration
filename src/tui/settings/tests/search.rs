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
        .find_map(|(nav, _)| nav.starts_with('▸').then(|| nav.trim_end().into()))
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
