use super::super::Hit;
use super::{Button, Mode, Panel};
use crate::tui::{
    theme::{HINT, active as accent, clean},
    widgets::{height, paragraph},
};
use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::Line,
    widgets::{Paragraph, Wrap},
};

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
        let log = self.log.as_deref().unwrap_or_default();
        let mut text = match self.mode {
            Mode::Preview => self.plan.lines.clone(),
            Mode::Advice => self.advice.lines().map(str::to_owned).collect(),
            _ => self
                .report
                .iter()
                .cloned()
                .chain(log.lines().map(str::to_owned))
                .collect(),
        };
        if self.mode == Mode::Log && self.process.is_some() {
            text.push("Running fixes…".into());
        }
        let p = Paragraph::new(text.iter().map(|s| clean(s)).collect::<Vec<_>>().join("\n"))
            .wrap(Wrap { trim: false });
        let mut body = area;
        body.height = area.height.saturating_sub(1);
        self.scroll = self
            .scroll
            .min(height(&p, body.width).saturating_sub(body.height));
        frame.render_widget(p.scroll((self.scroll, 0)), body);
        let mut bar = Rect::new(area.x, body.bottom(), area.width, 1);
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
        let indent = if width < 46 { "            " } else { "" };
        let mut lines = vec![(
            Line::from(format!("{indent}{}", self.title())).bold(),
            Some(0),
        )];
        for (i, c) in self.checks.iter().enumerate() {
            if i == count {
                lines.push((Line::from("Passed").bold(), None));
            }
            let name = clean(&c.name);
            let message = clean(&c.result.message);
            let line = if width < 46 {
                format!("            {name} · {message}")
            } else {
                let gap = gap(c.result.ok);
                format!("  {name:<26}{gap}{message}")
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
            .map(|(line, _)| height(&paragraph(line), width))
            .fold(0, u16::saturating_add)
    }
    fn overview(&self, frame: &mut Frame, area: Rect, hits: &mut Hits, focused: bool) {
        let lines = self.lines(area.width);
        let mut rows = vec![];
        let mut top = 0u16;
        let mut offset = 0;
        for (line, i) in lines {
            let p = paragraph(line);
            let h = height(&p, area.width);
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
            frame.render_widget(p, rect);
            let Some(i) = index else {
                continue;
            };
            self.fix_button(frame, rect, hits, i, active);
            if active {
                super::super::screen::highlight(frame, rect);
            }
        }
    }
    fn fix_button(
        &self,
        frame: &mut Frame,
        mut rect: Rect,
        hits: &mut Hits,
        i: usize,
        active: bool,
    ) {
        let count = self.problems();
        if count == 0 || i > count || !self.idle() {
            return;
        }
        let column = if rect.width < 46 { 0 } else { 28 };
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
