use super::wrap_indented;
use ratatui::{layout::Rect, text::Line};
use unicode_width::UnicodeWidthStr;

pub(in crate::tui) fn wrap_pair(
    prefix: &str,
    name: Line<'static>,
    value_col: usize,
    value: Line<'static>,
    width: u16,
) -> Vec<Line<'static>> {
    wrap_pair_rect(prefix, name, value_col, value, width).0
}

pub(in crate::tui) fn wrap_pair_rect(
    prefix: &str,
    name: Line<'static>,
    value_col: usize,
    value: Line<'static>,
    width: u16,
) -> (Vec<Line<'static>>, Option<Rect>) {
    let w = usize::from(width).max(1);
    let name_col = prefix.width();
    let name_w = name.width();
    let gap = value_col.saturating_sub(name_col + name_w);
    let has_value = value.width() > 0;
    if name_col + name_w + gap + value.width() <= w {
        let x = u16::try_from(name_col + name_w + gap).unwrap_or(u16::MAX);
        let rect = has_value.then(|| Rect::new(x, 0, width.saturating_sub(x), 1));
        return (vec![joined(prefix, name, gap, value)], rect);
    }
    if w.saturating_sub(value_col) >= 20 && name_col + name_w <= value_col {
        let head = joined(prefix, name, gap, Line::default());
        let lines = wrap_indented(&head, value, value_col, width);
        let x = u16::try_from(value_col).unwrap_or(u16::MAX);
        let h = u16::try_from(lines.len()).unwrap_or(u16::MAX);
        let rect = has_value.then(|| Rect::new(x, 0, width.saturating_sub(x), h));
        return (lines, rect);
    }
    let mut lines = wrap_indented(&Line::from(prefix.to_owned()), name, name_col, width);
    if !has_value {
        return (lines, None);
    }
    let start = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    let pad = Line::from(" ".repeat(name_col));
    let tail = wrap_indented(&pad, value, name_col, width);
    let x = u16::try_from(name_col).unwrap_or(u16::MAX);
    let h = u16::try_from(tail.len()).unwrap_or(u16::MAX);
    lines.extend(tail);
    (lines, Some(Rect::new(x, start, width.saturating_sub(x), h)))
}

fn joined(prefix: &str, name: Line<'static>, gap: usize, value: Line<'static>) -> Line<'static> {
    let mut line = Line::from(prefix.to_owned());
    line.spans.extend(name.spans);
    if gap > 0 {
        line.spans.push(" ".repeat(gap).into());
    }
    line.spans.extend(value.spans);
    line
}
