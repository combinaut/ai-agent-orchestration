use super::super::Hit;
use super::{Button, Mode, Panel};
use crate::tui::{
    theme::{HINT, clean},
    widgets::height,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::Line,
    widgets::{Paragraph, Wrap},
};

mod blocks;
mod overview;
mod paths;

type Hits = Vec<(Rect, Hit)>;

impl Panel {
    pub(in crate::tui::settings) fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        hits: &mut Hits,
        focused: bool,
    ) {
        match self.mode {
            _ if area.is_empty() => (),
            Mode::Overview => self.overview(frame, area, hits, focused),
            _ => self.detail(frame, area),
        }
    }
    fn detail(&mut self, frame: &mut Frame, area: Rect) {
        let body = detail_area(area);
        let lines = self
            .detail_lines()
            .into_iter()
            .flat_map(|line| paths::wrap(line, body.width))
            .collect::<Vec<_>>();
        let p = Paragraph::new(lines).wrap(Wrap { trim: true });
        let total = height(&p, body.width);
        self.scroll = self.scroll.min(total.saturating_sub(body.height));
        frame.render_widget(p.scroll((self.scroll, 0)), body);
        self.indicator(frame, area, self.scroll, total);
        self.plan.armed = self.mode == Mode::Preview && self.plan.runnable() && body.height > 0;
    }

    fn detail_lines(&self) -> Vec<Line<'static>> {
        match self.mode {
            Mode::Preview => self.preview_lines(),
            Mode::Advice => self
                .advice
                .lines()
                .map(|line| Line::from(clean(line)))
                .collect(),
            _ => self.log_lines(),
        }
    }

    fn preview_lines(&self) -> Vec<Line<'static>> {
        let count = self.plan.entries.len();
        let title = if count == 1 {
            "Run 1 fix".into()
        } else {
            format!("Run {count} fixes")
        };
        let mut lines = vec![Line::from(title).bold()];
        if self.plan.handoff {
            lines.push(Line::from(
                "Herdr runs last to hand off the running server.",
            ));
        }
        for (i, (name, text)) in self.plan.entries.iter().enumerate() {
            if i > 0 {
                lines.push(Line::default());
            }
            lines.push(Line::from(clean(name)).bold());
            lines.extend(text.lines().map(|line| Line::from(clean(line))));
        }
        if !self.plan.manual.is_empty() {
            lines.push(Line::default());
            lines.push(Line::from("Needs you").bold());
            lines.extend(self.plan.manual.iter().map(|s| Line::from(clean(s))));
        }
        lines
    }

    fn log_lines(&self) -> Vec<Line<'static>> {
        let mut lines: Vec<Line<'static>> = self
            .report
            .iter()
            .map(|line| Line::from(clean(line)))
            .collect();
        let log = self.log.as_deref().unwrap_or_default();
        if !log.is_empty() {
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.extend(
                log.lines()
                    .map(|line| Line::from(clean(&line.replace('\t', " ")))),
            );
        }
        if self.process.is_some() {
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.push(Line::from("Running fixes…"));
        }
        lines
    }

    fn indicator(&mut self, frame: &mut Frame, area: Rect, offset: u16, total: u16) {
        self.page_height = area.height.saturating_sub(1);
        let more = offset.saturating_add(self.page_height) < total;
        let text = match (offset > 0, more) {
            (true, true) => "↑ earlier · ↓ more",
            (true, false) => "↑ earlier",
            (false, true) => "↓ more",
            _ => return,
        };
        let row = Rect::new(area.x, area.bottom() - 1, area.width, 1);
        frame.render_widget(Line::from(text).right_aligned().style(HINT), row);
    }
}

fn detail_area(area: Rect) -> Rect {
    let inset = 3.min(area.width.saturating_sub(1));
    let width = area.width.saturating_sub(inset + 1).max(1);
    Rect::new(area.x + inset, area.y, width, area.height.saturating_sub(1))
}
