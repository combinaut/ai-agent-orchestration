use super::super::Hit;
use super::{Button, Mode, Panel};
use crate::tui::{
    theme::{HINT, active as accent, clean},
    widgets::height,
};
use ratatui::{
    Frame,
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
};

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
        if area.x == 0 {
            body = crate::tui::window::text_area(body);
        }
        self.scroll = self
            .scroll
            .min(height(&p, body.width).saturating_sub(body.height));
        frame.render_widget(p.scroll((self.scroll, 0)), body);
        self.detail_controls(frame, body, hits);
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
