use super::{
    App,
    pace::{age, pace, shade},
};
use crate::{
    Provider, Window,
    tui::{
        readings::{date, duration},
        theme::clean,
    },
};
use ratatui::{
    style::Color,
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

const INDENT: &str = "             ";
pub(super) const BAR: u16 = 20;

impl App {
    pub(super) fn styled(&self, s: impl Into<String>, color: Color) -> Span<'static> {
        if self.appearance.color {
            Span::styled(s.into(), color)
        } else {
            Span::raw(s.into())
        }
    }

    fn bar(&self, p: Provider, left: f64, tick: Option<u16>) -> Vec<Span<'static>> {
        let filled = (left / 5.).round_ties_even();
        (0..BAR)
            .map(|i| {
                if Some(i) == tick {
                    return self.styled("▎", Color::Red);
                }
                if f64::from(i) < filled {
                    return self.styled("🬋", shade(p));
                }
                self.styled(
                    if self.appearance.color { "🬋" } else { "─" },
                    Color::DarkGray,
                )
            })
            .collect()
    }

    pub(super) fn limit(
        &self,
        p: Provider,
        w: &Window,
        now: f64,
        loading: bool,
        scoped: bool,
        width: usize,
    ) -> Vec<Line<'static>> {
        let mut lines = vec![];
        let prefix = prefix(w, &mut lines, width);
        let max_w = u16::try_from(width).unwrap_or(u16::MAX);
        if w.reset.is_some_and(|r| r <= now) {
            lines.push(format!("{prefix}unknown").into());
            return lines;
        }
        let reset = reset_label(self.tab, w, now);
        let Some(used) = w.used else {
            let missing = if loading && w.reset.is_none() {
                "refreshing…".into()
            } else {
                format!("unknown  {reset}")
            };
            lines.extend(crate::tui::widgets::wrap::wrap_indented(
                &Line::from(prefix),
                missing.into(),
                INDENT.len(),
                max_w,
            ));
            return lines;
        };
        let left = 100. - used;
        let (text, color, tick) = pace(w, now);
        let head = Span::raw(format!("{prefix}{:<11}  ", format!("{left:.1}% left")));
        self.push_limit_row(&mut lines, head, self.bar(p, left, tick), &reset, width);
        let age_note = scoped
            .then_some(w.observed)
            .flatten()
            .map(|at| age(at, now));
        self.push_pace_row(&mut lines, text, color, age_note.as_deref(), max_w);
        lines
    }

    fn push_pace_row(
        &self,
        lines: &mut Vec<Line<'static>>,
        text: String,
        color: Color,
        age_note: Option<&str>,
        max_w: u16,
    ) {
        let mut pace_spans = vec![self.styled(text, color)];
        if let Some(note) = age_note {
            pace_spans.push(self.styled(format!(" · {note}"), Color::DarkGray));
        }
        lines.extend(crate::tui::widgets::wrap::wrap_indented(
            &Line::from(INDENT),
            Line::from(pace_spans),
            INDENT.len(),
            max_w,
        ));
    }

    fn push_limit_row(
        &self,
        lines: &mut Vec<Line<'static>>,
        head: Span<'static>,
        bar: Vec<Span<'static>>,
        reset: &str,
        width: usize,
    ) {
        let mut full = vec![head.clone()];
        full.extend(bar.iter().cloned());
        full.push(self.styled(format!("  {reset}"), Color::DarkGray));
        let full_line = Line::from(full);
        if full_line.width() <= width {
            lines.push(full_line);
            return;
        }
        let mut with_bar = vec![head.clone()];
        with_bar.extend(bar.iter().cloned());
        let bar_line = Line::from(with_bar);
        if bar_line.width() <= width {
            lines.push(bar_line);
        } else {
            lines.push(Line::from(head));
            let mut bar_row = vec![Span::raw(INDENT)];
            bar_row.extend(bar);
            lines.push(Line::from(bar_row));
        }
        lines.extend(crate::tui::widgets::wrap::wrap_indented(
            &Line::from(INDENT),
            Line::from(self.styled(reset.to_owned(), Color::DarkGray)),
            INDENT.len(),
            u16::try_from(width).unwrap_or(u16::MAX),
        ));
    }
}

fn reset_label(tab: usize, w: &Window, now: f64) -> String {
    match w.reset {
        None => "reset unknown".into(),
        Some(r) if tab == 0 => format!("resets in {}", duration(r - now)),
        Some(r) => format!("resets {}", date(r, "%a %d %b %H:%M")),
    }
}

fn prefix(w: &Window, lines: &mut Vec<Line<'static>>, max_width: usize) -> String {
    let text = clean(&w.label);
    let width = 2 + text.width();
    if width >= 13 {
        let w = u16::try_from(max_width).unwrap_or(u16::MAX);
        lines.extend(crate::tui::widgets::wrap::wrap_indented(
            &Line::from("  "),
            text.into(),
            2,
            w,
        ));
        INDENT.into()
    } else {
        format!("  {text}") + &" ".repeat(13 - width)
    }
}
