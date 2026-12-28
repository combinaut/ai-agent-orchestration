use super::{Provider, Window, window::Pace};
use crate::{domain::agents::family, tui::sidebar::icons::provider_glyph};
use serde_json::Value;

fn style(text: &str, rgb: &str, color: bool) -> String {
    if color {
        format!("\x1b[38;2;{rgb}m{text}\x1b[0m")
    } else {
        text.into()
    }
}
const GRAY: &str = "117;117;117";
const RED: &str = "202;67;63";
const GREEN: &str = "56;128;74";

fn reading(items: &Value, now: f64, color: bool) -> String {
    let weekly = items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Window::parse)
        .find(|w| w.label == super::WEEKLY && w.bucket.is_none() && w.group.is_none());
    let Some(w) = weekly.filter(|w| w.current(now)) else {
        return style("?", GRAY, color);
    };
    let (shade, arrow) = match w.pace(now).0 {
        Pace::Unknown => (GRAY, String::new()),
        Pace::Short => (RED, style("↑", RED, color)),
        Pace::Good => (GREEN, String::new()),
        Pace::Tight => ("151;110;16", String::new()),
    };
    let used = w.used.unwrap_or_default().round_ties_even().abs();
    style(&format!("{used:.0}%"), shade, color) + &arrow
}

fn tag(p: Provider, color: bool, icons: bool) -> String {
    let letter = match p {
        Provider::Claude => "C",
        Provider::Codex => "X",
        Provider::Gemini => "G",
    };
    let symbol = if icons {
        provider_glyph(p).to_string()
    } else {
        letter.into()
    };
    if color {
        family::paint(p.name(), &symbol)
    } else {
        symbol
    }
}

pub(crate) fn sample_line(color: bool, icons: bool) -> String {
    Provider::ALL
        .into_iter()
        .zip(["24%", "12%", "8%"])
        .map(|(p, pct)| format!("{} {}", tag(p, color, icons), style(pct, GREEN, color)))
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(crate) fn line(
    providers: &[Provider],
    cache: &Value,
    now: f64,
    color: bool,
    icons: bool,
) -> String {
    providers
        .iter()
        .map(|&p| {
            let tag = tag(p, color, icons);
            let value = reading(&cache["limits"][p.name()], now, color);
            format!("{tag} {value}")
        })
        .collect::<Vec<_>>()
        .join(" · ")
}
