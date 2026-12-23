mod buttons;
use super::{App, Hit, Item, Key, Mode};
use crate::{
    todo::follow::{printable, wrap},
    tui::theme,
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
                theme::ACTIVE
            } else {
                Style::new().light_magenta()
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
    fn footer(&self) -> String {
        let mut hints = vec![];
        if !matches!(self.mode, Mode::List) {
            match &self.mode {
                _ if self.gone => {}
                Mode::Answer(e) if e.options.is_empty() => hints.push("Enter sends"),
                Mode::Remind(_, Some(_)) => hints.push("Enter ok"),
                _ => hints.push("PgUp/PgDn scroll"),
            }
            hints.push("Esc cancels");
            return hints.join(" · ");
        }
        if let Some(item) = self.items.get(self.index) {
            hints.push("↑↓ or 1-9 select");
            if item.queued {
                hints.push("c cancel an answer not delivered yet");
            } else {
                hints.push("d dismiss");
                hints.push(["r reminder", "r cancel reminder"][usize::from(item.later)]);
                hints.push("a answer selected item");
                hints.push("Enter focus");
            }
        }
        hints.push("Esc/q close");
        hints.join(" · ")
    }

    pub(super) fn paint(&mut self, f: &mut Frame) {
        self.hits.clear();
        let area = crate::tui::window::content_area(f.area());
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
    fn bottom(&mut self, f: &mut Frame, area: Rect) -> u16 {
        let mut lines = vec![];
        let toggle = self.hidden > 0 && matches!(self.mode, Mode::List);
        if toggle {
            let verb = if self.show { "hide" } else { "show" };
            lines.push(Line::styled(
                format!("[s] {verb} reminders ({})", self.hidden),
                theme::SELECTED,
            ));
        }
        lines.extend(
            wrap(&self.footer(), usize::from(area.width))
                .into_iter()
                .map(|s| Line::styled(s.to_owned(), theme::FOOTER)),
        );
        if !self.status.is_empty() {
            lines.push(Line::from(theme::clean(&self.status)).yellow());
        }
        let height = cell(lines.len()).min(area.height.saturating_sub(3));
        let y = area.bottom() - height;
        if toggle {
            self.hits.push((
                Rect::new(area.x, y, cell(lines[0].width()).min(area.width), 1),
                Hit::Show,
            ));
        }
        f.render_widget(
            Paragraph::new(lines),
            Rect::new(area.x, y, area.width, height),
        );
        y
    }
}

fn cell(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}
