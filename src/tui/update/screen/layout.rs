use super::Mode;
use crate::tui::{
    theme::{HINT, clean},
    window,
};
use crossterm::event::KeyCode as Key;
use ratatui::{
    Frame,
    layout::{Alignment, Margin, Rect},
    text::Line,
};

pub(super) fn layout_buttons(
    buttons: Vec<(&'static str, Key)>,
    max_width: u16,
) -> (Vec<(Rect, Line<'static>, Key)>, Vec<u16>) {
    let mut x = 0;
    let mut row = 0;
    let mut laid_out = vec![];
    let mut row_widths = vec![0u16];
    for (label, key) in buttons {
        let line = window::button(label.trim(), key == Key::Char('u'), true);
        let width = u16::try_from(line.width())
            .unwrap_or_default()
            .min(max_width);
        if x > 0 && x + width > max_width {
            row += 1;
            x = 0;
            row_widths.push(0);
        }
        laid_out.push((Rect::new(x, row, width, 1), line, key));
        row_widths[usize::from(row)] = x + width;
        x += width + 2;
    }
    (laid_out, row_widths)
}

pub(super) fn padded(area: Rect, mode: Mode) -> Rect {
    if mode == Mode::Tab {
        return if area.width > 2 {
            area.inner(Margin::new(1, 0))
        } else {
            area
        };
    }
    let horizontal = if area.width >= 8 {
        2
    } else {
        u16::from(area.width > 2)
    };
    let vertical = u16::from(area.height >= 5);
    area.inner(Margin::new(horizontal, vertical))
}

pub(super) fn scroll_indicator(f: &mut Frame, row: Rect, offset: u16, visible: u16, total: u16) {
    let above = offset > 0;
    let below = offset.saturating_add(visible) < total;
    let text = match (above, below) {
        (true, true) => "↑ earlier · ↓ more",
        (true, false) => "↑ earlier",
        (false, true) => "↓ more",
        (false, false) => return,
    };
    f.render_widget(Line::from(text).right_aligned().style(HINT), row);
}

pub(super) fn bottom(f: &mut Frame, area: &mut Rect, text: &str, alignment: Alignment) {
    if area.height == 0 {
        return;
    }
    area.height -= 1;
    let mut row = Rect::new(area.x, area.bottom(), area.width, 1);
    let line = Line::from(clean(text)).style(HINT);
    if alignment == Alignment::Center && line.width() <= usize::from(row.width) {
        let width = u16::try_from(line.width()).unwrap_or_default();
        let frame = f.area();
        let x = frame.x + (frame.width - width) / 2;
        row.x = x.clamp(row.x, row.right() - width);
        row.width = width;
    }
    f.render_widget(line, row);
}
