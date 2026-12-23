use super::{
    App, Panel, Paths,
    limits::{age, pace},
};
use crate::{Window, tui::readings::duration};
use crossterm::event::{Event, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

#[test]
fn popup_tabs_divider_and_close_reach_the_frame() {
    let home = tempfile::tempdir().unwrap();
    let paths =
        Paths::resolve(|key| (key == "HOME").then(|| home.path().as_os_str().into())).unwrap();
    let mut app = App::new(paths, false);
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
    let mut app = App::new(paths, false);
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
