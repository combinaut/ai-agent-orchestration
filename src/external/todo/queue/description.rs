use super::{Duration, Labels, SystemTime, Value, printable};
fn stamp(at: f64) -> Option<String> {
    let time = jiff::Timestamp::try_from(
        SystemTime::UNIX_EPOCH.checked_add(Duration::try_from_secs_f64(at).ok()?)?,
    )
    .ok()?;
    Some(
        time.to_zoned_datetime(jiff::tz::TimeZone::system())
            .strftime("%H:%M")
            .to_string(),
    )
}

pub(super) fn description(record: &Value, labels: &Labels) -> Option<String> {
    let stamp = stamp(record["at"].as_f64()?)?;
    let reason = printable(record["failure"].as_str().unwrap_or_default());
    let suffix = if reason.is_empty() {
        String::new()
    } else {
        format!(" ({reason})")
    };
    let field = |key: &str| printable(record[key].as_str().unwrap_or_default());
    Some(format!(
        "Not delivered yet, queued {stamp}{suffix}: {}: {} = {}",
        printable(labels.name(record["architect"].as_str().unwrap_or_default())),
        field("text"),
        field("answer")
    ))
}
