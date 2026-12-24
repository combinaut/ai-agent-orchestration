use super::limits::BAR;
use crate::{Pace, Provider, Window, tui::readings::duration};
use ratatui::style::Color;

pub(in crate::tui::usage) fn age(stamp: f64, now: f64) -> String {
    if now - stamp < 60. {
        "updated just now".into()
    } else {
        format!("updated {} ago", duration(now - stamp))
    }
}

pub(in crate::tui::usage) fn shade(p: Provider) -> Color {
    crate::domain::agents::family::shade(p.name())
        .and_then(|hex| hex.parse().ok())
        .unwrap_or_default()
}

pub(in crate::tui::usage) fn pace(w: &Window, now: f64) -> (String, Color, Option<u16>) {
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
