mod buttons;
mod footer;
use super::{App, Hit, Item, Key, Mode};
use crate::{
    todo::follow::{printable, wrap},
    tui::{theme, window},
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Style, Stylize},
    text::{Line, Span},
    widgets::Paragraph,
};

struct Body {
    width: usize,
    lines: Vec<Line<'static>>,
    hits: Vec<(usize, usize, usize, Hit)>,
}

impl Body {
    fn text(&mut self, text: &str, hit: Hit, style: Style) {
        for part in wrap(text, self.width) {
            self.hits.push((self.lines.len(), 0, self.width, hit));
            self.lines.push(Line::styled(part.to_owned(), style));
        }
    }
    fn item(&mut self, item: &Item, i: usize, selected: bool, mode: &Mode, gone: bool) {
        let prefix = if gone {
            String::new()
        } else {
            format!("{}. ", i + 1)
        };
        let owner = printable(item.row.wait().owner);
        self.text(
            &format!("{prefix}{owner}"),
            Hit::Act(i, Key::Enter),
            if selected {
                theme::active()
            } else {
                theme::BOLD
            },
        );
        self.text(
            &item.label,
            Hit::Select(i),
            if selected {
                Style::new().bold()
            } else {
                Style::new()
            },
        );
        if selected && !matches!(mode, Mode::List) {
            self.editor(mode);
        } else if matches!(mode, Mode::List) {
            self.controls(i, item, selected);
        }
        self.lines.push(Line::default());
    }
}

impl App {
    pub(super) fn paint(&mut self, f: &mut Frame) {
        self.hits.clear();
        let area = window::content_area(f.area());
        if area.is_empty() {
            return;
        }
        let width = usize::from(area.width.max(1));
        let (body, range) = self.body(width);
        let head = format!("{} open · {} on reminder", self.open, self.hidden);
        f.render_widget(Line::from(head).dim(), area);
        let bottom = self.bottom(f, area);
        let body_y = area.y + 2;
        let room = usize::from(bottom.saturating_sub(body_y));
        if self.track {
            self.top = self
                .top
                .min(range.start)
                .max(range.end.saturating_sub(room));
        }
        self.top = self.top.min(body.lines.len().saturating_sub(room));
        for (y, x, w, hit) in body.hits {
            if (self.top..self.top + room).contains(&y) {
                self.hits.push((
                    Rect::new(area.x + cell(x), body_y + cell(y - self.top), cell(w), 1),
                    hit,
                ));
            }
        }
        let lines: Vec<_> = body.lines.into_iter().skip(self.top).take(room).collect();
        f.render_widget(
            Paragraph::new(lines),
            Rect::new(area.x, body_y, area.width, cell(room)),
        );
    }

    fn body(&self, width: usize) -> (Body, std::ops::Range<usize>) {
        let mut body = Body {
            width,
            lines: vec![],
            hits: vec![],
        };
        let mut range = 0..0;
        for (i, item) in self.items.iter().enumerate() {
            let start = body.lines.len();
            body.item(
                item,
                i,
                self.index == i,
                &self.mode,
                self.gone && i == self.index,
            );
            if i == self.index {
                range = start..body.lines.len().saturating_sub(1);
            }
        }
        if self.items.is_empty() {
            body.lines.push(
                if self.hidden > 0 {
                    "Everything is snoozed."
                } else {
                    "Nothing waits on you."
                }
                .into(),
            );
        }
        (body, range)
    }
}

fn cell(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}
