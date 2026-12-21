use super::{App, Focus, Hit, TABS, Tab};
use crate::tui::{
    theme::{ACTIVE, FOOTER, SELECTED, clean},
    widgets::{height, paragraph},
};
use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::Line,
    widgets::{Paragraph, Wrap},
};

fn take(area: &mut Rect, n: u16) -> Rect {
    let top = Rect::new(area.x, area.y, area.width, n.min(area.height));
    area.y += top.height;
    area.height -= top.height;
    top
}

fn bottom(frame: &mut Frame, area: &mut Rect, p: Paragraph<'_>, reserve: u16) {
    let n = height(&p, area.width).min(area.height.saturating_sub(reserve));
    area.height -= n;
    frame.render_widget(p, Rect::new(area.x, area.bottom(), area.width, n));
}

impl App {
    pub(in crate::tui) fn draw(&mut self, frame: &mut Frame) {
        let mut area = frame.area();
        self.hits.clear();
        self.tabs(frame, take(&mut area, 1));
        self.summary(frame, &mut area);
        if let Some(q) = &self.query {
            frame.render_widget(
                Line::from(format!(" / {q}▏")).style(FOOTER),
                take(&mut area, 1),
            );
        } else if self.tab == Tab::Advanced && area.height > 3 {
            let path = clean(&self.store.path().display().to_string());
            frame.render_widget(
                Line::from(format!(" Settings file: {path}")),
                take(&mut area, 1),
            );
            let mut button = take(&mut area, 1);
            button.width = button.width.min(23);
            frame.render_widget(Line::from(" [ Open in editor · o ]").style(FOOTER), button);
            self.hits.push((button, Hit::Open));
        }
        self.body(frame, area);
    }

    fn tabs(&mut self, frame: &mut Frame, area: Rect) {
        let active = if self.query.is_some() {
            self.current().map_or(self.tab, |r| r.tab)
        } else {
            self.tab
        };
        let mut x = area.x;
        for &(tab, name) in &TABS[first_tab(active, area.width)..] {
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

    fn summary(&self, frame: &mut Frame, area: &mut Rect) {
        let wrap = Wrap { trim: true };
        bottom(
            frame,
            area,
            Paragraph::new(self.footer()).wrap(wrap).style(FOOTER),
            4,
        );
        self.notices(frame, area, wrap);
        let details = self.details();
        if !details.is_empty() {
            bottom(frame, area, Paragraph::new(details).wrap(wrap), 2);
        }
        if self.status_open() {
            bottom(
                frame,
                area,
                Paragraph::new(self.preview()).wrap(wrap).cyan(),
                2,
            );
        }
    }

    fn notices(&self, frame: &mut Frame, area: &mut Rect, wrap: Wrap) {
        let n = self.draft.edits.len();
        if !self.draft.pending.is_empty() {
            bottom(
                frame,
                area,
                Paragraph::new("Coordinator notification pending").yellow(),
                2,
            );
        }
        if n > 0 {
            let suffix = if n == 1 { "" } else { "s" };
            bottom(
                frame,
                area,
                Paragraph::new(format!("{n} change{suffix} not applied")).yellow(),
                2,
            );
        }
        for text in [&self.error, &self.notice] {
            if !text.is_empty() {
                bottom(
                    frame,
                    area,
                    Paragraph::new(clean(text)).wrap(wrap).yellow(),
                    1,
                );
            }
        }
    }
    fn body(&mut self, frame: &mut Frame, area: Rect) {
        let (items, selected) = self.items(area.width);
        let mut lines = vec![];
        let mut offset = 0u16;
        let mut y = 0u16;
        for item in items {
            let active = item.index == Some(selected);
            let line = if active {
                item.line.style(SELECTED)
            } else {
                item.line
            };
            let h = height(&paragraph(line.clone()), area.width);
            let end = y.saturating_add(h);
            if active {
                offset = end.saturating_sub(area.height);
            }
            lines.push((line, item.index, y, h));
            y = end;
        }
        self.paint(frame, area, lines, offset);
    }

    fn paint(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        lines: Vec<(Line<'static>, Option<usize>, u16, u16)>,
        offset: u16,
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
            if let Some(i) = index
                && selectable
            {
                self.hits.push((rect, Hit::Row(i)));
            }
        }
    }
}

fn first_tab(active: Tab, width: u16) -> usize {
    let mut start = 0;
    let end = active as usize;
    while start < end
        && TABS[start..=end]
            .iter()
            .map(|(_, s)| s.len() + 2)
            .sum::<usize>()
            > usize::from(width)
    {
        start += 1;
    }
    start
}
