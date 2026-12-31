use super::{Pace, Window};
use std::time::Duration;

pub(crate) struct PaceSummary {
    pub text: String,
    pub status: Pace,
    pub tick: Option<u16>,
}

pub(crate) fn duration(seconds: f64) -> String {
    let minutes = Duration::try_from_secs_f64(seconds)
        .unwrap_or_default()
        .as_secs()
        / 60;
    if minutes == 0 {
        return "<1m".into();
    }
    [
        (minutes / 1440, "d"),
        (minutes / 60 % 24, "h"),
        (minutes % 60, "m"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .take(2)
    .map(|(n, u)| format!("{n}{u}"))
    .collect::<Vec<_>>()
    .join(" ")
}

pub(crate) fn summary(w: &Window, now: f64, bar_width: u16) -> PaceSummary {
    let (status, remaining) = w.pace(now);
    let left = remaining.unwrap_or_default();
    let mut tick = None;
    let mut text = match status {
        Pace::Good => "lasts until reset".into(),
        Pace::Tight => "tight · lasts until reset".into(),
        Pace::Unknown => "pace unknown".into(),
        Pace::Short => {
            let ratio = left / (w.reset.unwrap_or(now) - now);
            tick = Some(
                (1..bar_width)
                    .take_while(|n| f64::from(*n) <= ratio * f64::from(bar_width))
                    .last()
                    .unwrap_or_default(),
            );
            if left > 0. {
                format!("runs out in {}", duration(left))
            } else {
                "at this pace, already out".into()
            }
        }
    };
    if let Some(reserve) = w.reserve(now) {
        text = format!("{reserve}% in reserve · {text}");
    }
    PaceSummary { text, status, tick }
}
