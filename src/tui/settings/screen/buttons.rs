use super::{Frame, Hit, Line, Rect};
use crate::tui::window;

type Button = (&'static str, bool, Hit);
type Row = Vec<(Line<'static>, Hit)>;

pub(in crate::tui::settings) fn draw(
    frame: &mut Frame,
    area: Rect,
    hits: &mut Vec<(Rect, Hit)>,
    buttons: Vec<Button>,
) {
    draw_row(frame, area, hits, styled(buttons), 2);
}

fn styled(buttons: Vec<Button>) -> Row {
    buttons
        .into_iter()
        .map(|(label, primary, hit)| (window::button(label, primary, true), hit))
        .collect()
}

fn draw_row(frame: &mut Frame, area: Rect, hits: &mut Vec<(Rect, Hit)>, row: Row, gap: u16) {
    let mut x = area.x + area.width.saturating_sub(width(&row, gap)) / 2;
    for (line, hit) in row {
        let w = line_width(&line);
        if x + w > area.right() {
            break;
        }
        let rect = Rect::new(x, area.y, w, 1);
        frame.render_widget(line, rect);
        hits.push((rect, hit));
        x += w + gap;
    }
}

pub(super) fn update(
    frame: &mut Frame,
    area: Rect,
    hits: &mut Vec<(Rect, Hit)>,
    pending: Option<&'static str>,
) {
    let compact = pending.map(|_| "a");
    let choices = [
        ("u Update now", pending, "esc close"),
        ("u Update", pending, "esc close"),
        ("u Update", compact, "esc close"),
        ("u", compact, "esc close"),
        ("u", compact, "esc"),
    ];
    for (update, apply, close) in choices {
        let row = styled(actions(update, apply, close));
        if width(&row, 2) <= area.width {
            draw_row(frame, area, hits, row, 2);
            return;
        }
    }
    let keys = actions("u", compact, "esc")
        .into_iter()
        .map(|(key, primary, hit)| {
            (
                Line::styled(key, window::button(key, primary, true).style),
                hit,
            )
        })
        .collect();
    draw_row(frame, area, hits, keys, 1);
}

fn actions(update: &'static str, apply: Option<&'static str>, close: &'static str) -> Vec<Button> {
    let mut buttons = vec![(update, true, Hit::Update)];
    if let Some(label) = apply {
        buttons.push((label, false, Hit::Apply));
    }
    buttons.push((close, false, Hit::Close));
    buttons
}

fn line_width(line: &Line<'_>) -> u16 {
    u16::try_from(line.width()).unwrap_or_default()
}

fn width(row: &Row, gap: u16) -> u16 {
    row.iter()
        .map(|(line, _)| line_width(line) + gap)
        .sum::<u16>()
        .saturating_sub(gap)
}
