use super::Picker;
use super::{App, Key, Mode};
use crate::tui::theme::{HINT, MUTED, accent, active, clean};
use ratatui::{
    Frame,
    layout::Rect,
    style::Stylize,
    text::Line,
    widgets::{Paragraph, Wrap},
};

impl App {
    pub(in crate::tui) fn rows(&self, width: u16, at_edge: bool) -> u16 {
        if self.advice.is_some() || !self.status.is_empty() {
            return u16::MAX;
        }
        let p = self.summary(at_edge);
        crate::tui::widgets::height(&p, width).saturating_add(u16::from(self.offered()))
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
                (" [ esc close ] ", Key::Esc),
            ],
            Picker::Closed => vec![(" [ esc close ] ", Key::Esc)],
        }
    }

    fn controls(&mut self, f: &mut Frame, area: &mut Rect) {
        self.hits.clear();
        let bottom = area.bottom();
        let mut x = 0;
        let mut row = 0;
        let mut buttons = vec![];
        for (label, key) in self.buttons() {
            let width = u16::try_from(label.len())
                .unwrap_or_default()
                .min(area.width);
            if x + width > area.width {
                row += 1;
                x = 0;
            }
            buttons.push((Rect::new(x, row, width, 1), label, key));
            x += width + 1;
        }
        if buttons.is_empty() || area.is_empty() {
            return;
        }
        area.height = area.height.saturating_sub(row + 1);
        for (mut rect, label, key) in buttons {
            rect.y += area.bottom();
            rect.x += area.x;
            if rect.bottom() > bottom {
                continue;
            }
            let style = if key == Key::Char('u') {
                active()
            } else {
                MUTED
            };
            f.render_widget(Line::from(label).style(style), rect);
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
        let p = self.summary(area.x == 0);
        let rows = u16::try_from(p.line_count(area.width)).unwrap_or(u16::MAX);
        self.scroll = self.scroll.min(rows.saturating_sub(area.height));
        f.render_widget(p.scroll((self.scroll, 0)), area);
    }

    fn summary(&self, at_edge: bool) -> Paragraph<'static> {
        let text = if self.text.is_empty() {
            "Checking for updates..."
        } else {
            &self.text
        };
        let lines = text
            .lines()
            .enumerate()
            .map(|(i, line)| {
                let mut text = Line::from(clean(line));
                if at_edge && !line.is_empty() && !line.starts_with("- ") {
                    text.spans.insert(0, " ".into());
                }
                if i == 0 || line.ends_with(':') {
                    text.bold().fg(accent())
                } else {
                    text
                }
            })
            .collect::<Vec<_>>();
        Paragraph::new(lines).wrap(Wrap { trim: false })
    }
}

fn bottom(f: &mut Frame, area: &mut Rect, text: &str) {
    if area.height == 0 {
        return;
    }
    area.height -= 1;
    let row = Rect::new(area.x, area.bottom(), area.width, 1);
    let row = if row.x == 0 {
        crate::tui::window::text_area(row)
    } else {
        row
    };
    f.render_widget(Line::from(clean(text)).style(HINT), row);
}
