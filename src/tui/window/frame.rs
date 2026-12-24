use crate::tui::theme;
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    style::Style,
    text::{Line, Span},
};

pub(in crate::tui) fn text_area(area: Rect) -> Rect {
    area.inner(Margin::new(1, 0))
}

pub(in crate::tui) fn divider(frame: &mut Frame, row: Rect) {
    frame.render_widget(
        Line::styled("─".repeat(usize::from(row.width)), theme::HINT),
        row,
    );
}

pub(in crate::tui) fn tab(label: &str, active: bool, color: bool) -> Span<'static> {
    let style = match (active, color) {
        (true, true) => theme::active(),
        (true, false) => theme::BOLD,
        _ => Style::default(),
    };
    Span::styled(format!(" {label} "), style)
}

pub(in crate::tui) fn button(label: &str, primary: bool, color: bool) -> Line<'static> {
    if color && (cfg!(test) || std::env::var_os("NO_COLOR").is_none()) {
        Line::styled(format!(" {label} "), theme::button_style(primary))
    } else {
        Line::styled(format!("[ {label} ]"), theme::BOLD)
    }
}

pub(in crate::tui) fn buttons(
    frame: &mut Frame,
    area: Rect,
    primary: Option<&str>,
    close: &str,
    color: bool,
) -> (Option<Rect>, Rect) {
    let primary = primary.map(|label| button(label, true, color));
    let close = button(close, false, color);
    let width = |line: &Line<'_>| u16::try_from(line.width()).unwrap_or(u16::MAX);
    let first_width = primary.as_ref().map_or(0, width);
    let gap = u16::from(primary.is_some()) * 2;
    let total = first_width
        .saturating_add(gap)
        .saturating_add(width(&close));
    let x = area.x + area.width.saturating_sub(total) / 2;
    let first_area = Rect::new(x, area.y, first_width.min(area.width), area.height);
    let close_x = first_area.right().saturating_add(gap).min(area.right());
    let close_area = Rect::new(
        close_x,
        area.y,
        width(&close).min(area.right() - close_x),
        area.height,
    );
    let first = primary.map(|line| {
        frame.render_widget(line, first_area);
        first_area
    });
    frame.render_widget(close, close_area);
    (first, close_area)
}
