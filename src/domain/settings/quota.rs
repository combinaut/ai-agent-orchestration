use jiff::Timestamp;
use serde_json::Value;
use std::time::Duration;

pub(crate) fn avoidance(state: &Value, name: &str, now: f64) -> Option<f64> {
    let legacy = &state["worker_preference"];
    let current = state["worker_avoidances"][name].as_f64();
    let old = legacy["until"].as_f64().filter(|_| legacy["avoid"] == name);
    current
        .into_iter()
        .chain(old)
        .filter(|&t| now < t && t < 253_402_300_799.0)
        .max_by(f64::total_cmp)
}

fn active(state: &Value, name: &str, now: f64) -> Option<String> {
    let until = avoidance(state, name, now)?;
    let duration = Duration::try_from_secs_f64(until).ok()?;
    let micros = i64::try_from((duration.as_nanos() + 500) / 1000).ok()?;
    let date = Timestamp::from_microsecond(micros).ok()?;
    let precision = if micros % 1_000_000 == 0 { 0 } else { 6 };
    Some(format!("{date:.precision$}").replace('Z', "+00:00"))
}

pub(super) fn lines(text: &str, now: f64) -> String {
    let state = serde_json::from_str(text).unwrap_or_default();
    let (names, dates): (Vec<_>, Vec<_>) = ["claude", "codex", "gemini"]
        .into_iter()
        .filter_map(|name| Some((name, active(&state, name, now)?)))
        .unzip();
    format!(
        "ORCH_WORKER_AVOID={}\nORCH_WORKER_AVOID_UNTIL={}\n",
        names.join(","),
        dates.join(",")
    )
}

#[test]
fn quota_excludes_the_timestamp_ceiling() {
    let state = r#"{"worker_avoidances":{"codex":253402300799},
                    "worker_preference":{"avoid":"codex","until":60}}"#;
    assert_eq!(
        lines(state, 0.0),
        lines(r#"{"worker_avoidances":{"codex":60}}"#, 0.0)
    );
}
