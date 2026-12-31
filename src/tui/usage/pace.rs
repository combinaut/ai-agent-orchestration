use super::limits::BAR;
use crate::{Pace, Provider, Window, domain::usage::pace as shared, tui::readings::duration};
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
    let info = shared::summary(w, now, BAR);
    let color = match info.status {
        Pace::Good => Color::Green,
        Pace::Tight => Color::Yellow,
        Pace::Unknown => Color::DarkGray,
        Pace::Short => Color::Red,
    };
    (info.text, color, info.tick)
}
