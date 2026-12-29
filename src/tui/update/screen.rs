use super::{App, Key, Mode, Picker};
use crate::tui::{
    theme::{HINT, clean},
    window,
};
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    text::Line,
    widgets::Paragraph,
};

impl App {
    pub(in crate::tui) fn rows(&self, width: u16) -> u16 {
        if self.advice.is_some() || !self.status.is_empty() {
            return u16::MAX;
        }
        let inner_width = padded(Rect::new(0, 0, width, 1), self.mode).width;
        let content = u16::try_from(self.doc.render(inner_width).len()).unwrap_or(u16::MAX);
        let controls = if self.offered() { 2 } else { 0 };
        content.saturating_add(controls)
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

    fn controls(&mut self, f: &mut Frame, area: &mut Rect) -> bool {
        self.hits.clear();
        let bottom = area.bottom();
        let (buttons, row_widths) = layout_buttons(self.buttons(), area.width);
        if buttons.is_empty() || area.is_empty() {
            return false;
        }
        let rows = u16::try_from(row_widths.len()).unwrap_or(u16::MAX);
        area.height = area.height.saturating_sub(rows);
        for (mut rect, line, key) in buttons {
            let row_width = row_widths[usize::from(rect.y)];
            rect.y += area.bottom();
            rect.x += area.x + area.width.saturating_sub(row_width) / 2;
            if rect.bottom() > bottom {
                continue;
            }
            f.render_widget(line, rect);
            self.hits.push((rect, key));
        }
        true
    }

    pub(in crate::tui) fn paint(&mut self, f: &mut Frame, area: Rect) {
        let mut inner = padded(area, self.mode);
        if inner.is_empty() {
            return;
        }
        if self.controls(f, &mut inner) && inner.height > 1 {
            inner.height -= 1;
        }
        if let Picker::Open(Some(entry)) = &self.picker {
            bottom(f, &mut inner, &format!("Remind in (30m, 3h): {entry}▏"));
        }
        if !self.status.is_empty() {
            bottom(f, &mut inner, &self.status);
        }
        if self.advice.is_some() {
            bottom(f, &mut inner, "Checking model and tool updates...");
        }
        let lines = self.doc.render(inner.width);
        let total = u16::try_from(lines.len()).unwrap_or(u16::MAX);
        let indicator = (total > inner.height && inner.height > 1).then(|| {
            inner.height -= 1;
            Rect::new(inner.x, inner.bottom(), inner.width, 1)
        });
        self.page_height = inner.height.max(1);
        self.scroll = self.scroll.min(total.saturating_sub(inner.height));
        f.render_widget(Paragraph::new(lines).scroll((self.scroll, 0)), inner);
        if let Some(row) = indicator {
            scroll_indicator(f, row, self.scroll, inner.height, total);
        }
    }
}

fn layout_buttons(
    buttons: Vec<(&'static str, Key)>,
    max_width: u16,
) -> (Vec<(Rect, Line<'static>, Key)>, Vec<u16>) {
    let mut x = 0;
    let mut row = 0;
    let mut laid_out = vec![];
    let mut row_widths = vec![0u16];
    for (label, key) in buttons {
        let line = window::button(label.trim(), key == Key::Char('u'), true);
        let width = u16::try_from(line.width())
            .unwrap_or_default()
            .min(max_width);
        if x > 0 && x + width > max_width {
            row += 1;
            x = 0;
            row_widths.push(0);
        }
        laid_out.push((Rect::new(x, row, width, 1), line, key));
        row_widths[usize::from(row)] = x + width;
        x += width + 2;
    }
    (laid_out, row_widths)
}

fn padded(area: Rect, mode: Mode) -> Rect {
    if mode == Mode::Tab {
        return if area.width > 2 {
            area.inner(Margin::new(1, 0))
        } else {
            area
        };
    }
    let horizontal = if area.width >= 8 {
        2
    } else {
        u16::from(area.width > 2)
    };
    let vertical = u16::from(area.height >= 5);
    area.inner(Margin::new(horizontal, vertical))
}

fn scroll_indicator(f: &mut Frame, row: Rect, offset: u16, visible: u16, total: u16) {
    let above = offset > 0;
    let below = offset.saturating_add(visible) < total;
    let text = match (above, below) {
        (true, true) => "↑ earlier · ↓ more",
        (true, false) => "↑ earlier",
        (false, true) => "↓ more",
        (false, false) => return,
    };
    f.render_widget(Line::from(text).right_aligned().style(HINT), row);
}

fn bottom(f: &mut Frame, area: &mut Rect, text: &str) {
    if area.height == 0 {
        return;
    }
    area.height -= 1;
    let row = Rect::new(area.x, area.bottom(), area.width, 1);
    f.render_widget(Line::from(clean(text)).style(HINT), row);
}
