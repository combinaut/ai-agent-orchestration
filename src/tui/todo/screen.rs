mod buttons;
mod footer;
#[cfg(test)]
mod tests;
use super::{App, Hit, Item, Key, Mode};
use crate::{
    todo::follow::printable,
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
        self.push_wrapped(&Line::default(), text, 0, hit, style);
    }
    fn indented(&mut self, text: &str, indent: usize, hit: Hit, style: Style) {
        self.push_wrapped(&" ".repeat(indent).into(), text, indent, hit, style);
    }
    fn push_wrapped(
        &mut self,
        prefix: &Line<'static>,
        text: &str,
        indent: usize,
        hit: Hit,
        style: Style,
    ) {
        let width = u16::try_from(self.width).unwrap_or(u16::MAX);
        let lines = crate::tui::widgets::wrap::wrap_indented(
            prefix,
            Line::styled(text.to_owned(), style),
            indent,
            width,
        );
        for line in lines {
            self.hits.push((self.lines.len(), 0, self.width, hit));
            self.lines.push(line);
        }
    }
    fn item(&mut self, item: &Item, i: usize, selected: bool, mode: &Mode, gone: bool) {
        let shortcut = if gone {
            String::new()
        } else {
            format!("  [{}]", i + 1)
        };
        let owner = owner(item);
        let first = self.lines.len();
        let style = if selected {
            theme::active()
        } else {
            theme::BOLD
        };
        self.indented(
            &format!("{owner}{shortcut}"),
            2,
            Hit::Act(i, Key::Enter),
            style,
        );
        if selected {
            self.lines[first].spans.insert(0, Span::raw("▸"));
        }
        let label_style = if selected {
            Style::new().bold()
        } else {
            Style::new()
        };
        self.text(&item.label, Hit::Select(i), label_style);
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
        let area = f.area();
        let text = window::text_area(area);
        if text.is_empty() {
            return;
        }
        let width = usize::from(text.width);
        let (body, range) = self.body(width);
        let head = format!("{} open · {} on reminder", self.open, self.hidden);
        f.render_widget(Line::from(head).dim(), text);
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
                    Rect::new(text.x + cell(x), body_y + cell(y - self.top), cell(w), 1),
                    hit,
                ));
            }
        }
        for (i, line) in body.lines.into_iter().skip(self.top).take(room).enumerate() {
            self.paint_line(f, Rect::new(area.x, body_y + cell(i), area.width, 1), line);
        }
    }

    fn paint_line(&mut self, f: &mut Frame, row: Rect, mut line: Line<'static>) {
        let selected = line.spans.first().is_some_and(|span| span.content == "▸");
        if selected {
            line.spans.remove(0);
            f.buffer_mut().set_style(row, theme::active());
            if let Some((rect, _)) = self.hits.iter_mut().find(|(rect, _)| rect.y == row.y) {
                *rect = row;
            }
        }
        f.render_widget(line, window::text_area(row));
        if selected {
            f.render_widget(Line::from(" ▸"), row);
        }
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

fn owner(item: &Item) -> String {
    let row = &item.row;
    let heading = crate::domain::todo::follow::visible_heading(&row.heading, &row.source);
    let wait = row.wait();
    if !heading.is_empty()
        && heading != row.source
        && heading.strip_suffix(".md") != Some(wait.owner)
    {
        return printable(heading);
    }
    printable(
        wait.target()
            .filter(|name| agent_name(name))
            .unwrap_or(wait.owner),
    )
}

fn agent_name(name: &str) -> bool {
    use crate::domain::agents::{architect::Names, start::valid_name};
    name == "Coordinator"
        || valid_name(name)
        || name
            .strip_prefix("Architect::")
            .is_some_and(|area| Names::new(area).is_ok())
}
