use crate::Provider;
use std::time::Duration;

pub(super) fn duration(seconds: f64) -> String {
    crate::domain::usage::pace::duration(seconds)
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
