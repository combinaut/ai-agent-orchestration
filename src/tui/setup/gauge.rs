use super::{App, Frame, theme};
use ratatui::{
    layout::{
        Constraint::{Length, Min},
        Layout, Rect,
    },
    style::Color,
    text::Line,
    widgets::Gauge,
};

const TRACK: Color = Color::Rgb(192, 192, 192);

impl App {
    pub(super) fn gauge(&self, frame: &mut Frame, area: Rect) {
        let total: usize = self.groups.iter().map(|g| g.rows.len()).sum();
        let percent = u16::try_from(self.current * 100 / total.max(1))
            .unwrap_or(100)
            .min(100);
        draw(frame, area, percent, theme::accent());
    }
}

fn draw(frame: &mut Frame, area: Rect, percent: u16, accent: Color) {
    let [track, label] = Layout::horizontal([Min(0), Length(5)]).areas(area);
    let bar = Gauge::default()
        .gauge_style(theme::BOLD.fg(accent).bg(TRACK))
        .percent(percent)
        .label("");
    frame.render_widget(bar, track);
    frame.render_widget(Line::from(format!("{percent}%")).right_aligned(), label);
}

#[test]
fn progress_shows_plain_percentage_beside_the_bar() {
    use ratatui::{Terminal, backend::TestBackend, buffer::Cell};
    let mut terminal = Terminal::new(TestBackend::new(21, 1)).unwrap();
    for accent in [Color::Blue, Color::Reset] {
        terminal.draw(|f| draw(f, f.area(), 50, accent)).unwrap();
        let cells = terminal.backend().buffer();
        assert_eq!(cells[(7, 0)].fg, accent);
        assert_eq!(cells[(8, 0)].bg, TRACK);
        assert_eq!(cells[(15, 0)].bg, TRACK);
        assert_eq!(cells[(18, 0)], Cell::new("5"));
        assert_eq!(cells[(19, 0)], Cell::new("0"));
        assert_eq!(cells[(20, 0)], Cell::new("%"));
    }
}
