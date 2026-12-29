mod layout;

use super::{App, Hit, Key, Mode, Picker, document::LinkSpan};
use layout::{bottom, layout_buttons, padded, scroll_indicator};
use ratatui::{Frame, layout::Rect, widgets::Paragraph};

const KEEP_GOING: &str = "You can close this. The update keeps going.";

impl App {
    pub(in crate::tui) fn rows(&self, width: u16) -> u16 {
        if self.advice.is_some() || self.updating() || !self.status.is_empty() {
            return u16::MAX;
        }
        let inner_width = padded(Rect::new(0, 0, width, 1), self.mode).width;
        let content = u16::try_from(self.doc.render(inner_width).lines.len()).unwrap_or(u16::MAX);
        let (buttons, row_widths) = layout_buttons(self.buttons(), inner_width);
        let controls = if buttons.is_empty() {
            0
        } else {
            u16::try_from(row_widths.len())
                .unwrap_or(u16::MAX)
                .saturating_add(1)
        };
        content.saturating_add(controls)
    }

    fn buttons(&self) -> Vec<(&'static str, Key)> {
        if self.mode == Mode::Tab {
            return self.tab_buttons();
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
            Picker::Closed if self.offered() => self.offer_buttons(),
            Picker::Closed => vec![("esc close", Key::Esc)],
        }
    }

    fn tab_buttons(&self) -> Vec<(&'static str, Key)> {
        if !self.offered() {
            return vec![];
        }
        let mut buttons = vec![(" u Update now ", Key::Char('u'))];
        if self.release_url().is_some() {
            buttons.push((" g GitHub ", Key::Char('g')));
        }
        buttons
    }

    fn offer_buttons(&self) -> Vec<(&'static str, Key)> {
        let mut buttons = vec![
            (" u Update now ", Key::Char('u')),
            (" r Remind ", Key::Char('r')),
        ];
        if self.release_url().is_some() {
            buttons.push((" g GitHub ", Key::Char('g')));
        }
        buttons.push(("esc close", Key::Esc));
        buttons
    }

    fn controls(&mut self, f: &mut Frame, area: &mut Rect) -> bool {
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
            self.hits.push((rect, Hit::Key(key)));
        }
        true
    }

    pub(in crate::tui) fn paint(&mut self, f: &mut Frame, area: Rect) {
        self.hits.clear();
        let mut inner = padded(area, self.mode);
        if inner.is_empty() {
            return;
        }
        if self.controls(f, &mut inner) && inner.height > 1 {
            inner.height -= 1;
        }
        self.paint_status(f, &mut inner);
        let rendered = self.doc.render(inner.width);
        let total = u16::try_from(rendered.lines.len()).unwrap_or(u16::MAX);
        let indicator = (total > inner.height && inner.height > 1).then(|| {
            inner.height -= 1;
            Rect::new(inner.x, inner.bottom(), inner.width, 1)
        });
        self.page_height = inner.height.max(1);
        self.scroll = self.scroll.min(total.saturating_sub(inner.height));
        f.render_widget(
            Paragraph::new(rendered.lines).scroll((self.scroll, 0)),
            inner,
        );
        self.record_links(&rendered.links, inner);
        if let Some(row) = indicator {
            scroll_indicator(f, row, self.scroll, inner.height, total);
        }
    }

    fn paint_status(&self, f: &mut Frame, inner: &mut Rect) {
        if let Picker::Open(Some(entry)) = &self.picker {
            bottom(f, inner, &format!("Remind in (30m, 3h): {entry}▏"));
        }
        if !self.status.is_empty() {
            bottom(f, inner, &self.status);
        }
        if self.advice.is_some() {
            bottom(f, inner, "Checking model and tool updates...");
        }
        if self.updating() {
            bottom(f, inner, KEEP_GOING);
        }
    }

    fn record_links(&mut self, links: &[LinkSpan], inner: Rect) {
        let start = usize::from(self.scroll);
        let visible = usize::from(inner.height);
        for link in links {
            let Some(offset) = link.line.checked_sub(start) else {
                continue;
            };
            if offset >= visible || link.x.saturating_add(link.width) > inner.width {
                continue;
            }
            let Ok(row) = u16::try_from(offset) else {
                continue;
            };
            let rect = Rect::new(inner.x + link.x, inner.y + row, link.width, 1);
            self.hits.push((rect, Hit::Link(link.url.clone())));
        }
    }
}
