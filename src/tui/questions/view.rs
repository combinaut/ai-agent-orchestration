use super::{App, Frame, Mode, Rect, Text, reminder, theme, widgets, window};
use ansi_to_tui::IntoText;
use ratatui::{
    style::Color,
    widgets::{Paragraph, Wrap},
};
use std::fmt::Write;

const HINT: &str = "1-9 answer · t type an answer · d dismiss · r remind me later";
fn block(text: Text<'_>) -> Paragraph<'_> {
    Paragraph::new(text).wrap(Wrap { trim: false })
}
impl App {
    fn render(&mut self, width: u16) -> Text<'static> {
        if self.view.failed {
            return self.doc.question.plain.clone().into();
        }
        if let Some((_, text)) = self.view.cache.iter().find(|(w, _)| *w == width) {
            return text.clone();
        }
        if let Some(text) = self.doc.render(width).and_then(|raw| raw.into_text().ok()) {
            if self.view.cache.len() >= 4 {
                self.view.cache.remove(0);
            }
            self.view.cache.push((width, text.clone()));
            return text;
        }
        eprintln!("question-pane: mdcat unavailable; showing plain text.");
        self.view.failed = true;
        self.doc.question.plain.clone().into()
    }
    fn controls(&self) -> String {
        match &self.mode {
            Mode::Browse => HINT.into(),
            Mode::Picker => {
                let mut picks = String::from("Remind me in:\n");
                for (i, label) in reminder::PICKS.iter().enumerate() {
                    let _ = write!(picks, "[{}] {label}  ", i + 1);
                }
                picks.push_str("[t] type · Esc cancels");
                picks
            }
            Mode::Answer(input) => {
                format!("Your answer: {}▏\nEnter ok · Esc cancels", input.value())
            }
            Mode::Duration(input) => format!(
                "Remind in (30m, 3h): {}▏\nEnter ok · Esc cancels",
                input.value()
            ),
            Mode::Sent | Mode::Pending(_) | Mode::Exit => String::new(),
        }
    }
    pub(super) fn draw(&mut self, f: &mut Frame<'_>) {
        self.view.hits.clear();
        let area = self.close_row(f, window::text_area(f.area()));
        if area.is_empty() {
            return;
        }
        let body = self.render(area.width);
        let controls = self.controls();
        let footer = block(controls.as_str().into()).style(theme::HINT);
        let bottom = if controls.is_empty() {
            0
        } else {
            widgets::height(&footer, area.width)
        };
        let footer_height = bottom.min(area.height.saturating_sub(1).max(1));
        let mut y = area.bottom() - footer_height;
        f.render_widget(
            footer.scroll((bottom - footer_height, 0)),
            Rect::new(area.x, y, area.width, footer_height),
        );
        if !self.status.is_empty() {
            let status = block(self.status.as_str().into()).style(Color::Indexed(214));
            let h = widgets::height(&status, area.width).min(y.saturating_sub(area.y + 1));
            y -= h;
            f.render_widget(status, Rect::new(area.x, y, area.width, h));
        }
        let rect = Rect::new(area.x, area.y, area.width, y - area.y);
        self.body(f, rect, &body);
    }
    fn close_row(&mut self, f: &mut Frame, mut area: Rect) -> Rect {
        self.view.close = Rect::ZERO;
        if !area.is_empty() && matches!(self.mode, Mode::Browse | Mode::Sent) {
            area.height -= 1;
            let row = Rect::new(area.x, area.bottom(), area.width, 1);
            self.view.close = window::buttons(f, row, None, "[ esc close ]", true).1;
        }
        area
    }
    fn body(&mut self, f: &mut Frame<'_>, rect: Rect, body: &Text<'_>) {
        let p = block(body.clone());
        self.view.limit = widgets::height(&p, rect.width).saturating_sub(rect.height);
        self.view.scroll = self.view.scroll.min(self.view.limit);
        if matches!(self.mode, Mode::Browse) {
            self.option_hits(rect, body);
        }
        f.render_widget(p.scroll((self.view.scroll, 0)), rect);
    }
    fn option_hits(&mut self, rect: Rect, body: &Text<'_>) {
        let mut offset = 0u16;
        for line in &body.lines {
            let top = offset.saturating_sub(self.view.scroll);
            offset = offset.saturating_add(widgets::height(
                &widgets::paragraph(line.clone()),
                rect.width,
            ));
            let end = offset.saturating_sub(self.view.scroll).min(rect.height);
            if end > top
                && let Some(id) = self.doc.question.click(&line.to_string())
            {
                self.view
                    .hits
                    .push((Rect::new(rect.x, rect.y + top, rect.width, end - top), id));
            }
        }
    }
}
