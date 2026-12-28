use super::Picker;
use super::{App, Key, Mode};
use crate::tui::{
    theme::{HINT, accent, clean},
    widgets::wrap,
    window,
};
use ratatui::{Frame, layout::Rect, style::Stylize, text::Line, widgets::Paragraph};

impl App {
    pub(in crate::tui) fn rows(&self, width: u16) -> u16 {
        if self.advice.is_some() || !self.status.is_empty() {
            return u16::MAX;
        }
        u16::try_from(self.summary(width).len())
            .unwrap_or(u16::MAX)
            .saturating_add(u16::from(self.offered()))
    }
    fn buttons(&self) -> Vec<(&'static str, Key)> {
        if self.mode == Mode::Tab {
            return if self.offered() {
                vec![(" u Update now ", Key::Char('u'))]
            } else {
                vec![]
            };
        }
        match self.picker {
            Picker::Open(None) => vec![
                (" 1 15m ", Key::Char('1')),
                (" 2 1h ", Key::Char('2')),
                (" 3 2h ", Key::Char('3')),
                (" 4 4h ", Key::Char('4')),
                (" 5 Tomorrow 9am ", Key::Char('5')),
                (" t Type ", Key::Char('t')),
                (" Esc Back ", Key::Esc),
            ],
            Picker::Open(Some(_)) => vec![(" Enter OK ", Key::Enter), (" Esc Back ", Key::Esc)],
            Picker::Closed if self.offered() => vec![
                (" u Update now ", Key::Char('u')),
                (" r Remind ", Key::Char('r')),
                ("esc close", Key::Esc),
            ],
            Picker::Closed => vec![("esc close", Key::Esc)],
        }
    }

    fn controls(&mut self, f: &mut Frame, area: &mut Rect) {
        self.hits.clear();
        let bottom = area.bottom();
        let mut x = 0;
        let mut row = 0;
        let mut buttons = vec![];
        for (label, key) in self.buttons() {
            let line = window::button(label.trim(), key == Key::Char('u'), true);
            let width = u16::try_from(line.width())
                .unwrap_or_default()
                .min(area.width);
            if x + width > area.width {
                row += 1;
                x = 0;
            }
            buttons.push((Rect::new(x, row, width, 1), line, key));
            x += width + 2;
        }
        if buttons.is_empty() || area.is_empty() {
            return;
        }
        area.height = area.height.saturating_sub(row + 1);
        for (mut rect, line, key) in buttons {
            rect.y += area.bottom();
            rect.x += area.x;
            if rect.bottom() > bottom {
                continue;
            }
            f.render_widget(line, rect);
            self.hits.push((rect, key));
        }
    }

    pub(in crate::tui) fn paint(&mut self, f: &mut Frame, mut area: Rect) {
        self.controls(f, &mut area);
        if let Picker::Open(Some(entry)) = &self.picker {
            bottom(f, &mut area, &format!("Remind in (30m, 3h): {entry}▏"));
        }
        if !self.status.is_empty() {
            bottom(f, &mut area, &self.status);
        }
        if self.advice.is_some() {
            bottom(f, &mut area, "Checking model and tool updates...");
        }
        let lines = self.summary(area.width);
        let rows = u16::try_from(lines.len()).unwrap_or(u16::MAX);
        self.scroll = self.scroll.min(rows.saturating_sub(area.height));
        f.render_widget(Paragraph::new(lines).scroll((self.scroll, 0)), area);
    }

    fn summary(&self, width: u16) -> Vec<Line<'static>> {
        let text = if self.text.is_empty() {
            "Checking for updates..."
        } else {
            &self.text
        };
        let mut lines = Vec::new();
        for (i, line) in text.lines().enumerate() {
            if line.is_empty() {
                lines.push(Line::default());
                continue;
            }
            let styled = if i == 0 || line.ends_with(':') {
                Line::from(clean(line)).bold().fg(accent())
            } else {
                Line::from(clean(line))
            };
            lines.extend(wrap::wrap_indented(&" ".into(), styled, 1, width));
        }
        lines
    }
}

fn bottom(f: &mut Frame, area: &mut Rect, text: &str) {
    if area.height == 0 {
        return;
    }
    area.height -= 1;
    let row = Rect::new(area.x, area.bottom(), area.width, 1);
    let row = crate::tui::window::text_area(row);
    f.render_widget(Line::from(clean(text)).style(HINT), row);
}
