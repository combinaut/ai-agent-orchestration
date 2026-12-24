use super::{Button, Hits, Mode, Panel, button, clean, height};
use crate::tui::widgets::paragraph;
use ratatui::{Frame, layout::Rect, style::Stylize, text::Line};

impl Panel {
    fn title(&self) -> &'static str {
        let count = self.problems();
        if self.job.is_some() {
            if self.asking {
                "Asking Claude…"
            } else {
                "Checking…"
            }
        } else if self.process.is_some() {
            "Running fixes…"
        } else if self.checks.is_empty() {
            "Checking…"
        } else if count == 0 {
            "All checks passed"
        } else {
            "Problems"
        }
    }
    fn lines(&self, width: u16) -> Vec<(Line<'static>, Option<usize>)> {
        let count = self.problems();
        let mut lines = vec![(Line::from(format!("   {}", self.title())).bold(), Some(0))];

        for (i, c) in self.checks.iter().enumerate() {
            if i == count {
                lines.push((Line::default(), None));
                lines.push((Line::from(" Passed").bold(), None));
            }
            let name = clean(&c.name);
            let message = clean(&c.result.message);
            let line = if width < 46 {
                format!("   {name} · {message}")
            } else {
                let gap = gap(c.result.ok);
                format!("   {name:<26}{gap}{message}")
            };
            lines.push((Line::from(line), Some(i + 1)));
        }
        lines
    }
    pub(in crate::tui::settings) fn rows(&self, width: u16) -> u16 {
        if self.mode != Mode::Overview {
            return u16::MAX;
        }
        self.lines(width)
            .into_iter()
            .map(|(line, index)| height(&paragraph(line), self.line_width(width, index)))
            .fold(0, u16::saturating_add)
    }
    pub(super) fn overview(&self, frame: &mut Frame, area: Rect, hits: &mut Hits, focused: bool) {
        let lines = self.lines(area.width);
        let mut rows = vec![];
        let mut top = 0u16;
        let mut offset = 0;
        for (line, i) in lines {
            let p = paragraph(line);
            let h = height(&p, self.line_width(area.width, i));
            rows.push((p, i, top, h));
            if i == Some(self.index) {
                offset = top.saturating_add(h).saturating_sub(area.height).min(top);
            }
            top = top.saturating_add(h);
        }
        for (p, index, y, h) in rows {
            if y < offset || y - offset >= area.height {
                continue;
            }
            let rect = Rect::new(
                area.x,
                area.y + (y - offset),
                area.width,
                h.min(area.height - (y - offset)),
            );
            let active = focused && index == Some(self.index);
            let width = self.line_width(rect.width, index);
            frame.render_widget(p, Rect { width, ..rect });
            if let Some(i) = index {
                self.paint_selection(frame, rect, hits, i, active);
            }
        }
    }
    fn paint_selection(
        &self,
        frame: &mut Frame,
        rect: Rect,
        hits: &mut Hits,
        i: usize,
        active: bool,
    ) {
        self.fix_button(frame, rect, hits, i, active);
        if !active {
            return;
        }
        if rect.width > 1 {
            frame.render_widget(Line::from("▸"), Rect::new(rect.x + 1, rect.y, 1, 1));
        }
        crate::tui::settings::screen::highlight(frame, rect);
    }
    fn fix_available(&self, i: usize) -> bool {
        let count = self.problems();
        count > 0 && i <= count && self.idle()
    }
    fn line_width(&self, width: u16, index: Option<usize>) -> u16 {
        if width < 46 && index.is_some_and(|i| self.fix_available(i)) && width > 13 {
            return width - 12;
        }
        width
    }
    fn fix_button(
        &self,
        frame: &mut Frame,
        mut rect: Rect,
        hits: &mut Hits,
        i: usize,
        active: bool,
    ) {
        if !self.fix_available(i) {
            return;
        }
        let column = if rect.width < 46 {
            self.line_width(rect.width, Some(i))
        } else {
            29
        };
        if column == rect.width {
            return;
        }
        rect.x += column;
        rect.width = rect.width.saturating_sub(column);
        rect.height = 1;
        button(
            frame,
            rect,
            hits,
            if i == 0 { "[ Fix all ]" } else { "[ Fix ]" },
            Button::Fix(i),
            active,
        );
    }
}
fn gap(ok: bool) -> &'static str {
    if ok { "" } else { "         " }
}
