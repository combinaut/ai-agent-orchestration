use super::super::Hit;
use super::{Button, Mode, Panel};
use crate::tui::{
    theme::{HINT, active as accent, clean},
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

type Hits = Vec<(Rect, Hit)>;

fn button(
    frame: &mut Frame,
    rect: Rect,
    hits: &mut Hits,
    text: &str,
    action: Button,
    active: bool,
) {
    let mut rect = rect;
    let width = u16::try_from(text.len()).unwrap_or_default();
    rect.width = rect.width.min(width);
    frame.render_widget(
        Line::from(text).style(if active { accent() } else { HINT }),
        rect,
    );
    hits.push((rect, Hit::Doctor(action)));
}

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
            _ => self.detail(frame, area, hits),
        }
    }
    fn detail(&mut self, frame: &mut Frame, area: Rect, hits: &mut Hits) {
        let lines = self.detail_lines();
        let p = Paragraph::new(lines).wrap(Wrap { trim: false });
        let body = detail_area(area);
        self.scroll = self
            .scroll
            .min(height(&p, body.width).saturating_sub(body.height));
        frame.render_widget(p.scroll((self.scroll, 0)), body);
        self.detail_controls(frame, body, hits);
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
        let mut lines = Vec::new();
        for (i, (name, text)) in self.plan.entries.iter().enumerate() {
            if i > 0 {
                lines.push(Line::default());
            }
            lines.push(Line::from(clean(name)).bold());
            lines.extend(text.lines().map(|line| Line::from(clean(line))));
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

    fn detail_controls(&mut self, frame: &mut Frame, body: Rect, hits: &mut Hits) {
        let mut bar = Rect::new(body.x, body.bottom(), body.width, 1);
        if self.mode == Mode::Preview && self.plan.runnable() && body.height > 0 {
            self.plan.armed = true;
            button(frame, bar, hits, "[ Run ]", Button::Run, false);
            bar.width = bar.width.saturating_sub(9);
            bar.x += 9;
            button(frame, bar, hits, "[ Cancel ]", Button::Cancel, false);
        } else {
            button(frame, bar, hits, "[ Back ]", Button::Cancel, false);
        }
    }
}

fn detail_area(area: Rect) -> Rect {
    let inset = 3.min(area.width.saturating_sub(1));
    let width = area.width.saturating_sub(inset + 1).max(1);
    Rect::new(area.x + inset, area.y, width, area.height.saturating_sub(1))
}
