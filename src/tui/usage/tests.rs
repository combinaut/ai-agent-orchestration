use super::{
    App, Panel, Paths,
    limits::{age, pace},
};
use crate::{Window, tui::readings::duration};
use ratatui::{Terminal, backend::TestBackend};

#[test]
fn popup_keeps_one_cell_of_padding() {
    let home = tempfile::tempdir().unwrap();
    let paths =
        Paths::resolve(|key| (key == "HOME").then(|| home.path().as_os_str().into())).unwrap();
    let mut app = App::new(paths, false);
    app.appearance.color = false;
    for width in [44, 80, 120, 200] {
        let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let cells = terminal.backend().buffer();
        let lines: Vec<String> = cells
            .content
            .chunks(usize::from(width))
            .map(|row| row.iter().map(ratatui::buffer::Cell::symbol).collect())
            .collect();
        assert_eq!(
            lines[2],
            format!(" {} ", "─".repeat(usize::from(width - 2)))
        );
        assert!(
            lines
                .iter()
                .all(|line| line.starts_with(' ') && line.ends_with(' '))
        );
        let screen = lines
            .iter()
            .map(|line| line.trim_end())
            .collect::<Vec<_>>()
            .join("\n");
        insta::assert_snapshot!(format!("usage_{width}"), screen);
    }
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
