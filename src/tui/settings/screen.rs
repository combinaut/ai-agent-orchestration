use super::{App, Focus, Hit, Page, Side};
use crate::tui::{
    theme,
    widgets::{height, paragraph},
};
use ratatui::{Frame, layout::Rect, text::Line};

type MeasuredRow = (Line<'static>, Option<usize>, u16, u16);

mod layout;
mod navigation;
use layout::{inset, take};
use navigation::{compact, split};
use ratatui::style::Stylize;
impl App {
    pub(in crate::tui) fn draw(&mut self, frame: &mut Frame) {
        let mut area = frame.area();
        self.hits.clear();
        self.footer_rows(frame, &mut area);
        let (list, page) = split(frame, area, self.side);
        self.navigation(frame, list);
        if !page.is_empty() {
            self.page_view(frame, page);
        }
    }

    fn page_view(&mut self, frame: &mut Frame, mut area: Rect) {
        self.page_heading(frame, take(&mut area, 1));
        take(&mut area, 1);
        self.header(frame, &mut area);
        self.summary(frame, &mut area);
        if area.is_empty() {
            return;
        }
        if self.update_open() {
            self.update.paint(frame, area);
        } else if self.doctor_open() {
            self.doctor
                .draw(frame, area, &mut self.hits, self.side == Side::Page);
        } else {
            self.body(frame, area);
        }
    }

    fn page_heading(&mut self, frame: &mut Frame, mut area: Rect) {
        if compact(frame) && area.width >= 4 {
            let back = Rect::new(area.x, area.y, 4, area.height);
            frame.render_widget(Line::from(" ‹  ").style(theme::HINT), back);
            self.hits.push((back, Hit::BackToList));
            area.x += back.width;
            area.width -= back.width;
        }
        let title = if self.query.is_some() {
            "Search results"
        } else {
            self.page.title()
        };
        let area = inset(area, u16::from(area.x == 0));
        frame.render_widget(Line::from(title).bold(), area);
        self.hits.push((area, Hit::PageHeading));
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
            let line = item.marked(
                active && index != previous && self.side == Side::Page,
                area.x == 0,
            );
            previous = index;
            let h = height(&paragraph(line.clone()), area.width);
            let end = y.saturating_add(h);
            if active {
                offset = end.saturating_sub(area.height).min(y);
            }
            lines.push((line, index, y, h));
            y = end;
        }
        if self.status_open() {
            offset = status_offset(&lines, self.index, y, area.height, offset);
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
        for (line, index, start, h) in lines {
            if start.saturating_add(h) <= offset {
                continue;
            }
            let y = area.y.saturating_add(start.saturating_sub(offset));
            if y >= area.bottom() {
                break;
            }
            let skip = offset.saturating_sub(start);
            let rect = Rect::new(area.x, y, area.width, (h - skip).min(area.bottom() - y));
            frame.render_widget(paragraph(line).scroll((skip, 0)), rect);
            self.paint_selection(frame, rect, index, selected);
        }
    }
    fn paint_selection(
        &mut self,
        frame: &mut Frame,
        rect: Rect,
        index: Option<usize>,
        selected: usize,
    ) {
        let Some(index) = index else { return };
        if index == selected && self.side == Side::Page {
            highlight(frame, rect);
        }
        if self.sidebar.picking() {
            self.hits.push((rect, Hit::Swatch(index)));
        } else if matches!(self.focus, Focus::Browse) {
            self.hits.push((rect, Hit::Row(index)));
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

fn status_offset(
    lines: &[MeasuredRow],
    selected: usize,
    end: u16,
    height: u16,
    selected_offset: u16,
) -> u16 {
    let start = lines
        .iter()
        .find(|(_, index, _, _)| *index == Some(selected))
        .map_or(0, |(_, _, start, _)| *start);
    if end.saturating_sub(start) <= height {
        end.saturating_sub(height)
    } else {
        selected_offset
    }
}
