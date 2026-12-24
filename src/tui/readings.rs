use crate::Provider;
use std::time::Duration;

pub(super) fn duration(seconds: f64) -> String {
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

pub(super) fn date(seconds: f64, format: &str) -> String {
    let stamp = Duration::try_from_secs_f64(seconds)
        .ok()
        .and_then(|d| std::time::UNIX_EPOCH.checked_add(d))
        .and_then(|t| jiff::Timestamp::try_from(t).ok());
    stamp.map_or_else(
        || "unknown".into(),
        |t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime(format)
                .to_string()
        },
    )
}

pub(super) fn name(p: Provider) -> &'static str {
    match p {
        Provider::Claude => "Claude",
        Provider::Codex => "Codex",
        Provider::Gemini => "Gemini",
    }
}
