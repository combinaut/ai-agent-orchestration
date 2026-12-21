use super::App;
use crate::{
    Pace, Provider, Window,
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
const BAR: u16 = 20;
pub(super) fn age(stamp: f64, now: f64) -> String {
    if now - stamp < 60. {
        "updated just now".into()
    } else {
        format!("updated {} ago", duration(now - stamp))
    }
}

pub(super) fn shade(p: Provider) -> Color {
    match p {
        Provider::Claude => Color::Rgb(219, 135, 99),
        Provider::Codex => Color::Rgb(73, 193, 201),
        Provider::Gemini => Color::Rgb(105, 185, 121),
    }
}

pub(super) fn pace(w: &Window, now: f64) -> (String, Color, Option<u16>) {
    let (status, remaining) = w.pace(now);
    let left = remaining.unwrap_or_default();
    let mut tick = None;
    let (mut message, color) = match status {
        Pace::Good => ("lasts until reset".into(), Color::Green),
        Pace::Tight => ("tight · lasts until reset".into(), Color::Yellow),
        Pace::Unknown => ("pace unknown".into(), Color::DarkGray),
        Pace::Short => {
            let ratio = left / (w.reset.unwrap_or(now) - now);
            tick = Some(
                (1..BAR)
                    .take_while(|n| f64::from(*n) <= ratio * f64::from(BAR))
                    .last()
                    .unwrap_or_default(),
            );
            let text = if left > 0. {
                format!("runs out in {}", duration(left))
            } else {
                "at this pace, already out".into()
            };
            (text, Color::Red)
        }
    };
    if let Some(reserve) = w.reserve(now) {
        message = format!("{reserve}% in reserve · {message}");
    }
    (message, color, tick)
}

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
    ) -> Vec<Line<'static>> {
        let mut lines = vec![];
        let prefix = prefix(w, &mut lines);
        if w.reset.is_some_and(|r| r <= now) {
            lines.push(format!("{prefix}unknown").into());
            return lines;
        }
        let reset = match w.reset {
            None => "reset unknown".into(),
            Some(r) if self.tab == 0 => format!("resets in {}", duration(r - now)),
            Some(r) => format!("resets {}", date(r, "%a %d %b %H:%M")),
        };
        let Some(used) = w.used else {
            let missing = if loading && w.reset.is_none() {
                "refreshing…".into()
            } else {
                format!("unknown  {reset}")
            };
            lines.push(format!("{prefix}{missing}").into());
            return lines;
        };
        let left = 100. - used;
        let (text, color, tick) = pace(w, now);
        let percent = format!("{left:.1}% left");
        let mut row = vec![Span::raw(format!("{prefix}{percent:<11}  "))];
        row.extend(self.bar(p, left, tick));
        row.push(self.styled(format!("  {reset}"), Color::DarkGray));
        lines.push(row.into());
        let mut row = vec![self.styled(format!("{INDENT}{text}"), color)];
        if scoped && let Some(at) = w.observed {
            row.push(self.styled(format!(" · {}", age(at, now)), Color::DarkGray));
        }
        lines.push(row.into());
        lines
    }
}

fn prefix(w: &Window, lines: &mut Vec<Line<'static>>) -> String {
    let label = format!("  {}", clean(&w.label));
    let width = label.width();
    if width >= 13 {
        lines.push(Line::from(label));
        INDENT.into()
    } else {
        label + &" ".repeat(13 - width)
    }
}
