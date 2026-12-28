use super::{
    App, Panel, Paths,
    pace::{age, pace},
};
use crate::{Window, tui::readings::duration};
use crossterm::event::{Event, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

#[test]
fn popup_tabs_divider_and_close_reach_the_frame() {
    let home = tempfile::tempdir().unwrap();
    let paths =
        Paths::resolve(|key| (key == "HOME").then(|| home.path().as_os_str().into())).unwrap();
    let mut app = App::new(paths, false, crate::Provider::ALL.to_vec());
    app.appearance.color = false;
    for width in [44, 80, 94, 120, 200] {
        let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let cells = terminal.backend().buffer();
        let lines: Vec<String> = cells
            .content
            .chunks(usize::from(width))
            .map(|row| row.iter().map(ratatui::buffer::Cell::symbol).collect())
            .collect();
        assert_eq!(lines[1], "─".repeat(usize::from(width)));
        assert!(lines[0].starts_with(" Overview"));
        assert_eq!(lines[23].trim(), "[ esc close ]");
        let screen = lines
            .iter()
            .map(|line| line.trim_end())
            .collect::<Vec<_>>()
            .join("\n");
        insta::assert_snapshot!(format!("usage_{width}"), screen);
    }
}

#[test]
fn tab_clicks_include_the_first_column_of_each_label() {
    let home = tempfile::tempdir().unwrap();
    let paths =
        Paths::resolve(|key| (key == "HOME").then(|| home.path().as_os_str().into())).unwrap();
    let mut app = App::new(paths, false, crate::Provider::ALL.to_vec());
    let claude = u16::try_from(app.tabs().spans[0].width()).unwrap() + 1;
    for width in [94, 44] {
        let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        app.input(&left_click(claude));
        assert_eq!(app.tab, 1);
        app.input(&left_click(0));
        assert_eq!(app.tab, 0);
    }
}

fn left_click(column: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row: 0,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn reserve_and_runout_tick_use_the_observation() {
    let mut row = Window {
        duration: Some(1000.),
        reset: Some(2000.),
        observed: Some(1500.),
        used: Some(25.),
        ..Window::default()
    };
    assert_eq!(pace(&row, 1500.).0, "25% in reserve · lasts until reset");
    row.used = Some(80.);
    assert_eq!(pace(&row, 1500.).2, Some(5));
    row.used = Some(100.);
    assert_eq!(pace(&row, 1500.).2, Some(0));
    assert_eq!(pace(&row, 2000.).0, "pace unknown");
}

#[test]
fn age_and_duration_units() {
    assert_eq!(age(95., 100.), "updated just now");
    assert_eq!(age(40., 100.), "updated 1m ago");
    assert_eq!(duration(0.), "<1m");
    assert_eq!(duration(90_061.), "1d 1h");
}

fn setup_usage_app(home: &std::path::Path) -> App {
    let paths = Paths::resolve(|key| (key == "HOME").then(|| home.as_os_str().into())).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let cache = home.join(".claude/coordinator/usage-cache.json");
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    let win = |label, used| {
        serde_json::json!({
            "label": label, "used": used, "observed": now,
            "duration": 604_800.0, "reset": now + 86_500.0
        })
    };
    std::fs::write(
        &cache,
        serde_json::json!({"limits": {"codex": [
            win("Weekly", 32.0),
            win("Weekly extended window label", 45.0),
        ]}})
        .to_string(),
    )
    .unwrap();
    let mut app = App::new(paths, false, crate::Provider::ALL.to_vec());
    app.appearance.color = false;
    app
}

fn render_usage(app: &mut App, width: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 28)).unwrap();
    terminal.draw(|f| app.draw(f)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(usize::from(width))
        .map(|r| {
            r.iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn limit_wraps_at_44_cols_without_cutting_reset_or_changing_80_and_94() {
    let home = tempfile::tempdir().unwrap();
    let mut app = setup_usage_app(home.path());
    let wide = render_usage(&mut app, 80);
    assert!(
        wide.lines()
            .any(|l| l.contains("68.0% left") && l.contains("resets in 1d")),
        "{wide}"
    );
    let narrow = render_usage(&mut app, 44);
    let collapsed = narrow.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(collapsed.contains("resets in 1d"), "{narrow}");
    assert!(collapsed.contains("lasts until reset"), "{narrow}");
    app.tab = 2;
    let codex_narrow = render_usage(&mut app, 44);
    let codex_collapsed = codex_narrow
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        codex_collapsed.contains("Weekly extended window label"),
        "{codex_narrow}"
    );
    app.tab = 1;
    let claude_narrow = render_usage(&mut app, 44);
    let claude_collapsed = claude_narrow
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        claude_collapsed.contains("closed this week"),
        "{claude_narrow}"
    );
}

#[test]
fn tabs_follow_provider_identity_and_ignore_hidden_shortcuts() {
    use crate::Provider::{self, Gemini};
    use crossterm::event::{KeyCode as Key, KeyEvent};
    let home = tempfile::tempdir().unwrap();
    let mut app = setup_usage_app(home.path());
    let press = |key: Key| Event::Key(KeyEvent::from(key));
    app.input(&press(Key::Left));
    assert_eq!(app.tab, 3);
    app.set_providers(vec![Gemini]);
    assert_eq!(app.tab, 1);
    app.input(&press(Key::Char('3')));
    assert_eq!(app.tab, 1);
    app.input(&press(Key::Right));
    assert_eq!(app.tab, 0);
    insta::assert_snapshot!("gemini_only", render_usage(&mut app, 44));
    app.input(&left_click(12));
    assert_eq!(app.tab, 1);
    app.set_providers(Provider::enabled("claude"));
    assert_eq!(app.tab, 0);
    insta::assert_snapshot!("claude_only", render_usage(&mut app, 44));
    app.set_providers(Provider::ALL.to_vec());
    assert!(render_usage(&mut app, 80).contains("Codex"));
}
