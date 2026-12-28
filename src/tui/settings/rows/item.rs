use crate::tui::{theme::clean, widgets::wrap};
use ratatui::{layout::Rect, style::Stylize, text::Line};
use unicode_width::UnicodeWidthStr;

pub(in crate::tui::settings) struct Item {
    pub line: Line<'static>,
    pub index: Option<usize>,
    pub indent: usize,
    pair: Option<(Line<'static>, usize, Line<'static>)>,
}

impl Item {
    pub(in crate::tui::settings) fn marked_lines(
        mut self,
        selected: bool,
        width: u16,
    ) -> (Vec<Line<'static>>, Option<Rect>) {
        let prefix = if self.index.is_some() {
            if selected { " ▸ " } else { "   " }
        } else {
            " "
        };
        if let Some((name, value_col, value)) = self.pair {
            return wrap::wrap_pair_rect(prefix, name, value_col, value, width);
        }
        self.line.spans.insert(0, prefix.into());
        let indent = self.indent + prefix.width();
        let lines = wrap::wrap_after_prefix(self.line, indent, width);
        let h = u16::try_from(lines.len()).unwrap_or(u16::MAX).max(1);
        let value = Some(Rect::new(29, 0, width.saturating_sub(29), h));
        (lines, value)
    }

    pub(in crate::tui::settings) fn heading(text: &str) -> Self {
        Self {
            line: Line::from(text.to_owned()).bold(),
            index: None,
            indent: 0,
            pair: None,
        }
    }

    pub(in crate::tui::settings) fn raw(
        index: Option<usize>,
        line: Line<'static>,
        indent: usize,
    ) -> Self {
        Self {
            line,
            index,
            indent,
            pair: None,
        }
    }

    pub(in crate::tui::settings) fn entry(index: usize, text: &str) -> Self {
        Self {
            line: Line::from(clean(text)),
            index: Some(index),
            indent: 0,
            pair: None,
        }
    }

    pub(in crate::tui::settings) fn pair(
        index: Option<usize>,
        name: impl Into<Line<'static>>,
        value_col: usize,
        value: impl Into<Line<'static>>,
    ) -> Self {
        Self {
            line: Line::default(),
            index,
            indent: 0,
            pair: Some((name.into(), value_col, value.into())),
        }
    }
}
