use crate::tui::theme;
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders},
};

pub(in crate::tui) fn content_area(area: Rect) -> Rect {
    area.inner(Margin::new(1, 1))
}

pub(in crate::tui) fn titled(frame: &mut Frame, area: Rect, title: &'static str) -> Rect {
    let block = Block::new()
        .borders(Borders::ALL)
        .border_style(theme::HINT)
        .title(Line::styled(format!(" {title} "), theme::BOLD));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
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

pub(in crate::tui) fn buttons(
    frame: &mut Frame,
    area: Rect,
    primary: Option<&str>,
    close: &str,
    color: bool,
) -> (Option<Rect>, Rect) {
    let first = primary.unwrap_or_default();
    let gap = u16::from(primary.is_some()) * 2;
    let size =
        |s: &str| u16::try_from(unicode_width::UnicodeWidthStr::width(s)).unwrap_or(u16::MAX);
    let total = size(first).saturating_add(gap).saturating_add(size(close));
    let x = area.x + area.width.saturating_sub(total) / 2;
    let first_area = Rect::new(x, area.y, size(first).min(area.width), area.height);
    let close_x = first_area.right().saturating_add(gap).min(area.right());
    let close_area = Rect::new(
        close_x,
        area.y,
        size(close).min(area.right() - close_x),
        area.height,
    );
    if let Some(label) = primary {
        let style = if color { theme::active() } else { theme::BOLD };
        frame.render_widget(Line::styled(label, style), first_area);
    }
    let style = if color { theme::MUTED } else { theme::BOLD };
    frame.render_widget(Line::styled(close, style), close_area);
    (primary.map(|_| first_area), close_area)
}
