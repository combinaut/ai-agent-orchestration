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
mod result;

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
        let p = Paragraph::new(lines).wrap(Wrap { trim: false });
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
            Mode::Result => self.result_lines(),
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
        let mut lines = vec![Line::default(), heading(title)];
        if self.plan.handoff {
            lines.push(Line::from(
                "Herdr runs last to hand off the running server.",
            ));
        }
        for (name, text) in &self.plan.entries {
            lines.push(Line::default());
            lines.push(marked("✗", name));
            lines.extend(text.lines().map(detail));
        }
        if !self.plan.manual.is_empty() {
            lines.push(Line::default());
            lines.push(heading("Needs you".into()));
            for (name, text) in &self.plan.manual {
                lines.push(marked("!", name));
                lines.extend(text.lines().map(detail));
            }
        }
        lines
    }

    fn log_lines(&self) -> Vec<Line<'static>> {
        self.report
            .iter()
            .filter(|step| step.command.is_none())
            .map(|step| Line::from(clean(&step.text)))
            .chain(
                self.log
                    .as_deref()
                    .unwrap_or_default()
                    .lines()
                    .map(|line| Line::from(clean(&line.replace('\t', " ")))),
            )
            .collect()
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

fn heading(title: String) -> Line<'static> {
    Line::from(title).bold().fg(crate::tui::theme::accent())
}

fn marked(mark: &str, name: &str) -> Line<'static> {
    Line::from(format!("  {mark} {}", clean(name))).bold()
}

fn detail(text: &str) -> Line<'static> {
    Line::from(format!("    {}", clean(text)))
}

fn detail_area(area: Rect) -> Rect {
    let inset = 3.min(area.width.saturating_sub(1));
    let width = area.width.saturating_sub(inset + 1).max(1);
    Rect::new(area.x + inset, area.y, width, area.height.saturating_sub(1))
}
