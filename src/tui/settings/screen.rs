use super::{App, Focus, Hit, TABS, Tab};
use crate::tui::{
    theme::{ACTIVE, FOOTER, SELECTED},
    widgets::{height, paragraph},
};
use ratatui::{Frame, layout::Rect, text::Line};

mod layout;
use layout::{padded, rule, take};
impl App {
    pub(in crate::tui) fn draw(&mut self, frame: &mut Frame) {
        let mut area = padded(frame.area());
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
        let mut x = area.x;
        for &(tab, name) in &TABS[super::pages::first_tab(active, area.width)..] {
            let width = u16::try_from(name.len() + 2).unwrap_or_default();
            if width > area.right() - x && tab != active {
                break;
            }
            let width = width.min(area.right() - x);
            let rect = Rect::new(x, area.y, width, area.height);
            let line = Line::from(format!(" {name} "));
            frame.render_widget(
                if active == tab {
                    line.style(ACTIVE)
                } else {
                    line.style(FOOTER)
                },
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
        for item in items {
            let active = item.index == Some(selected);
            let line = item.line;
            let h = height(&paragraph(line.clone()), area.width);
            let end = y.saturating_add(h);
            if active {
                offset = end.saturating_sub(area.height);
            }
            lines.push((line, item.index, y, h));
            y = end;
        }
        self.paint(frame, area, lines, offset, selected);
    }

    fn paint(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        lines: Vec<(Line<'static>, Option<usize>, u16, u16)>,
        offset: u16,
        selected: usize,
    ) {
        let selectable = self.current().is_some() && matches!(self.focus, Focus::Browse);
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
        row.iter_mut()
            .skip_while(|cell| cell.symbol().trim().is_empty())
            .for_each(select);
    }
}

fn select(cell: &mut ratatui::buffer::Cell) {
    let style = if cell.fg == ratatui::style::Color::Reset {
        SELECTED
    } else {
        SELECTED.fg(cell.fg)
    };
    cell.set_style(style);
}
