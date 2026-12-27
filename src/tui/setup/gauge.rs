use super::{App, Frame, theme};
use ratatui::{layout::Rect, style::Color, widgets::Gauge};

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
    if area.is_empty() {
        return;
    }
    let bar = Gauge::default()
        .gauge_style(theme::BOLD.fg(accent).bg(TRACK))
        .percent(percent);
    frame.render_widget(bar, area);
    for x in area.left()..area.right() {
        let cell = &mut frame.buffer_mut()[(x, area.y)];
        if matches!(cell.symbol().as_bytes(), [b'0'..=b'9' | b'%']) {
            cell.set_fg(theme::ink(cell.bg));
        }
    }
}

#[test]
fn progress_fills_from_the_left_and_uses_contrasting_label_ink() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(20, 1)).unwrap();
    for (accent, ink) in [(Color::Blue, Color::White), (Color::Yellow, Color::Black)] {
        terminal.draw(|f| draw(f, f.area(), 50, accent)).unwrap();
        let cells = terminal.backend().buffer();
        assert_eq!(cells[(0, 0)].fg, accent);
        assert_eq!(cells[(19, 0)].bg, TRACK);
        assert_eq!((cells[(9, 0)].bg, cells[(9, 0)].fg), (accent, ink));
        assert_eq!(
            (cells[(10, 0)].bg, cells[(10, 0)].fg),
            (TRACK, Color::Black)
        );
    }
}
