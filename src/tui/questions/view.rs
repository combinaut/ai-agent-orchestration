use super::{App, Frame, Mode, Rect, Text, reminder, theme, widgets, window};
use ansi_to_tui::IntoText;
use ratatui::{
    style::Color,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};
use std::fmt::Write;

const HINT: &str = "1-9 answer · t type an answer · d dismiss · r remind me later";
fn block(text: Text<'_>) -> Paragraph<'_> {
    Paragraph::new(text).wrap(Wrap { trim: false })
}
fn format_title(line: &mut Line<'_>) {
    if let [left, .., right] = line.spans.as_slice()
        && title_padding(left)
        && title_padding(right)
    {
        *line = Line::styled(line.to_string().trim().to_owned(), theme::BOLD);
    }
}

fn title_padding(span: &Span<'_>) -> bool {
    span.content == " " && span.style.bg.is_some() && span.style.fg == span.style.bg
}
impl App {
    fn render(&mut self, width: u16) -> Text<'static> {
        if self.view.failed {
            return self.doc.question.plain.clone().into();
        }
        if let Some((_, text)) = self.view.cache.iter().find(|(w, _)| *w == width) {
            return text.clone();
        }
        if let Some(mut text) = self.doc.render(width).and_then(|raw| raw.into_text().ok()) {
            text.lines.iter_mut().for_each(format_title);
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
        self.body(f, rect, body);
    }
    fn close_row(&mut self, f: &mut Frame, mut area: Rect) -> Rect {
        self.view.close = Rect::ZERO;
        if !area.is_empty() && matches!(self.mode, Mode::Browse | Mode::Sent) {
            area.height -= 1;
            let row = Rect::new(area.x, area.bottom(), area.width, 1);
            self.view.close = window::buttons(f, row, None, "esc close", true).1;
        }
        area
    }
    fn body(&mut self, f: &mut Frame<'_>, rect: Rect, mut body: Text<'static>) {
        let mut wrapped = Vec::new();
        let mut visible = Vec::new();
        let mut offset = 0u16;
        let mut active = None;
        for line in &mut body.lines {
            let (id, is_first) = self.option_line(line, &mut active);
            let indent = if id.is_some() { 2 } else { 0 };
            let lines = widgets::wrap::wrap_after_prefix(line.clone(), indent, rect.width);
            let h = u16::try_from(lines.len()).unwrap_or(u16::MAX).max(1);
            let begins_here = is_first && offset >= self.view.scroll;
            let top = offset.saturating_sub(self.view.scroll);
            offset = offset.saturating_add(h);
            let end = offset.saturating_sub(self.view.scroll).min(rect.height);
            if end > top
                && let Some(id) = id
            {
                let hit = Rect::new(rect.x - 1, rect.y + top, rect.width + 1, end - top);
                visible.push((hit, id, begins_here));
            }
            wrapped.extend(lines);
        }
        self.view.limit = offset.saturating_sub(rect.height);
        self.view.scroll = self.view.scroll.min(self.view.limit);
        f.render_widget(Paragraph::new(wrapped).scroll((self.view.scroll, 0)), rect);
        self.paint_option_markers(f, visible);
    }
    fn option_line(&self, line: &mut Line<'_>, active: &mut Option<char>) -> (Option<char>, bool) {
        if let Some(id) = self.format_option(line) {
            *active = Some(id);
            return (Some(id), true);
        }
        let text = line.to_string();
        let trimmed = text.trim();
        if active.is_some()
            && !trimmed.is_empty()
            && !trimmed.starts_with('━')
            && !trimmed.starts_with('#')
        {
            strip_prefix(line, text.len() - text.trim_start().len());
            line.spans.insert(0, Span::raw("  "));
            return (*active, false);
        }
        *active = None;
        (None, false)
    }
    fn format_option(&self, line: &mut Line<'_>) -> Option<char> {
        let text = line.to_string();
        let id = self.doc.question.click(&text)?;
        let label = text.trim_start().get(3..)?.trim_start();
        strip_prefix(line, text.len() - label.len());
        line.spans.insert(0, Span::raw("  "));
        Some(id)
    }
    fn paint_option_markers(&mut self, f: &mut Frame, visible: Vec<(Rect, char, bool)>) {
        for (hit, id, begins_here) in visible {
            if begins_here {
                f.render_widget(Line::from(format!(" {id}")), Rect { height: 1, ..hit });
            }
            if matches!(self.mode, Mode::Browse) {
                self.view.hits.push((hit, id));
            }
        }
    }
}

fn strip_prefix(line: &mut Line<'_>, mut prefix: usize) {
    line.spans.retain_mut(|span| {
        let skip = prefix.min(span.content.len());
        prefix -= skip;
        if skip == span.content.len() {
            return false;
        }
        if skip > 0 {
            span.content = span.content[skip..].to_owned().into();
        }
        true
    });
}
