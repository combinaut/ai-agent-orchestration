use super::{App, Focus, Hit, Tab};
use crate::tui::{
    theme,
    widgets::{height, paragraph},
    window,
};
use ratatui::{Frame, layout::Rect, text::Line};

type MeasuredRow = (Line<'static>, Option<usize>, u16, u16);

mod layout;
use layout::{rule, take};
impl App {
    pub(in crate::tui) fn draw(&mut self, frame: &mut Frame) {
        let mut area = window::content_area(frame.area());
        self.hits.clear();
        self.tabs(frame, take(&mut area, 1));
        rule(frame, &mut area);
        self.footer_rows(frame, &mut area);
        self.header(frame, &mut area);
        self.summary(frame, &mut area);
        if area.is_empty() {
            return;
        }
        if self.update_open() {
            self.update.paint(frame, area);
        } else if self.doctor_open() {
            self.doctor.draw(frame, area, &mut self.hits);
        } else {
            self.body(frame, area);
        }
    }

    fn tabs(&mut self, frame: &mut Frame, area: Rect) {
        let active = if self.query.is_some() {
            self.current().map_or(self.tab, |r| r.tab)
        } else {
            self.tab
        };
        let tabs = super::pages::visible_tabs(active, area.width);
        let mut x = area.x;
        for (tab, name, width) in tabs {
            let rect = Rect::new(x, area.y, width, area.height);
            frame.render_widget(
                Line::from(window::tab(&name.to_lowercase(), active == tab, true)),
                rect,
            );
            self.hits.push((rect, Hit::Tab(tab)));
            x += width;
        }
    }

    fn body(&mut self, frame: &mut Frame, area: Rect) {
        let (items, selected) = self.items(area.width);
        let mut lines = vec![];
        let mut offset = 0u16;
        let mut y = 0u16;
        let mut previous = None;
        for item in items {
            let index = item.index;
            let active = index == Some(selected);
            let line = item.marked(active && index != previous);
            previous = index;
            let h = height(&paragraph(line.clone()), area.width);
            let end = y.saturating_add(h);
            if active {
                offset = end.saturating_sub(area.height);
            }
            lines.push((line, index, y, h));
            y = end;
        }
        if self.status_open() {
            offset = status_offset(&lines, y, area.height, offset);
        }
        self.paint(frame, area, lines, offset, selected);
    }

    fn paint(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        lines: Vec<MeasuredRow>,
        offset: u16,
        selected: usize,
    ) {
        let selectable = matches!(self.focus, Focus::Browse) && !self.sidebar.picking();
        for (line, index, start, h) in lines {
            if start.saturating_add(h) <= offset {
                continue;
            }
            let y = area.y.saturating_add(start.saturating_sub(offset));
            if y >= area.bottom() {
                break;
            }
            let rect = Rect::new(area.x, y, area.width, h.min(area.bottom() - y));
            frame.render_widget(
                paragraph(line).scroll((offset.saturating_sub(start), 0)),
                rect,
            );
            if index == Some(selected) {
                highlight(frame, rect);
            }
            if let Some(i) = index
                && selectable
            {
                self.hits.push((rect, Hit::Row(i)));
            }
        }
    }
}

pub(super) fn highlight(frame: &mut Frame, area: Rect) {
    let buffer = frame.buffer_mut();
    for y in area.top()..area.bottom() {
        let start = buffer.index_of(area.x, y);
        let row = &mut buffer.content[start..start + usize::from(area.width)];
        row.iter_mut().for_each(select);
    }
}

fn select(cell: &mut ratatui::buffer::Cell) {
    let style = if cell.fg == ratatui::style::Color::Reset {
        theme::active()
    } else {
        theme::active().fg(cell.fg)
    };
    cell.set_style(style);
}

fn status_offset(lines: &[MeasuredRow], end: u16, height: u16, selected_offset: u16) -> u16 {
    let start = lines
        .iter()
        .find(|(line, _, _, _)| line.spans.first().is_some_and(|span| span.content == "▌"))
        .map_or(0, |(_, _, start, _)| *start);
    if end.saturating_sub(start) <= height {
        end.saturating_sub(height)
    } else {
        selected_offset
    }
}
