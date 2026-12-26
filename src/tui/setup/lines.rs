use super::{App, Frame, InstallAttempt, Stage, theme, widgets};
use ratatui::{layout::Rect, style::Stylize, widgets::Paragraph};
pub(super) fn fit_choice(text: &str, width: usize) -> ratatui::widgets::ListItem<'static> {
    use unicode_width::UnicodeWidthStr;
    if text.width() <= width {
        return ratatui::widgets::ListItem::new(text.to_owned());
    }
    let Some((left, right)) = text.rsplit_once("  ") else {
        return ratatui::widgets::ListItem::new(text.to_owned());
    };
    let (left, right) = (left.trim_end(), right.trim_start());
    if left.width() + 2 + right.width() <= width {
        return ratatui::widgets::ListItem::new(format!("{left}  {right}"));
    }
    ratatui::widgets::ListItem::new(vec![
        ratatui::text::Line::from(left.to_owned()),
        ratatui::text::Line::from(format!("  {right}")),
    ])
}

pub(super) fn draw_lines(
    f: &mut Frame,
    area: Rect,
    lines: Vec<(Paragraph<'_>, u16)>,
    selected: usize,
) -> u16 {
    let skip = lines
        .iter()
        .take(selected + 1)
        .fold(0u16, |n, (_, h)| n.saturating_add(*h))
        .saturating_sub(area.height);
    draw_from(f, area, lines, skip)
}

pub(super) fn draw_from(
    f: &mut Frame,
    area: Rect,
    lines: Vec<(Paragraph<'_>, u16)>,
    mut skip: u16,
) -> u16 {
    let mut y = area.y;
    for (p, height) in lines {
        if skip >= height {
            skip -= height;
            continue;
        }
        let rect = Rect::new(
            area.x,
            y,
            area.width,
            (height - skip).min(area.bottom() - y),
        );
        f.render_widget(p.scroll((skip, 0)), rect);
        y = rect.bottom();
        skip = 0;
        if y >= area.bottom() {
            break;
        }
    }
    y
}

pub(super) fn format_line(row: &str, is_selected: bool, width: u16) -> (Paragraph<'static>, u16) {
    let mut line = ratatui::text::Line::from(theme::clean(row));
    if row.starts_with("? ") {
        line = line.bold();
    } else if row.starts_with("  ") {
        line = line.style(theme::HINT);
    } else if is_selected {
        line = line.bold();
    }
    let wrapped = widgets::wrap::wrap_indented(&"  ".into(), line, 2, width);
    let height = u16::try_from(wrapped.len()).unwrap_or(u16::MAX).max(1);
    (Paragraph::new(wrapped), height)
}
pub(super) fn stop(app: &App) -> Paragraph<'static> {
    let message = if app.install_attempt == InstallAttempt::Started && app.stage != Stage::Install {
        "Files already installed stay in place."
    } else {
        "Nothing will be changed."
    };
    Paragraph::new(format!(
        "\n  Stop setup? {message}\n\n  Enter  stop      Esc  go on"
    ))
    .bold()
}

pub(super) fn overflow(area: &mut Rect, heights: &[usize]) -> Option<Rect> {
    if heights.iter().sum::<usize>() <= usize::from(area.height) || area.height < 2 {
        return None;
    }
    area.height -= 1;
    Some(Rect::new(area.x, area.bottom(), area.width, 1))
}

pub(super) fn more(f: &mut Frame, area: Rect, above: usize, below: usize) {
    let label = match (above, below) {
        (0, n) => format!("  ↓ {n} more"),
        (n, 0) => format!("  ↑ {n} more"),
        (a, b) => format!("  ↑ {a}   ↓ {b} more"),
    };
    f.render_widget(Paragraph::new(label).style(theme::HINT), area);
}

pub(super) fn visible_height(
    list: &ratatui::widgets::ListState,
    heights: &[usize],
    height: u16,
) -> u16 {
    let offset = list.offset();
    let selected = list.selected().unwrap_or(offset);
    let used: usize = heights
        .iter()
        .skip(offset)
        .take(selected.saturating_sub(offset) + 1)
        .sum();
    if offset > 0 && used < usize::from(height) && heights[offset - 1] > usize::from(height) - used
    {
        return u16::try_from(used).unwrap_or(height);
    }
    height
}

#[test]
fn help_uses_the_terminal_hint_style() {
    use ratatui::{buffer::Buffer, widgets::Widget};
    let area = Rect::new(0, 0, 20, 1);
    let mut buffer = Buffer::empty(area);
    format_line("  help", false, area.width)
        .0
        .render(area, &mut buffer);
    let cell = buffer.content.iter().find(|c| c.symbol() == "h").unwrap();
    assert!(cell.modifier.contains(ratatui::style::Modifier::DIM));
    assert_eq!(cell.fg, ratatui::style::Color::Reset);
}
