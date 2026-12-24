use super::{FIVE, WEEK, Window, window::epoch};
use serde_json::Value;

pub(super) fn parse(v: &Value, now: f64) -> Option<Vec<Window>> {
    let cmd = &v["command"];
    if v["status"] != "SUCCESS" || cmd["name"] != "usage" {
        return None;
    }
    Some(
        cmd["data"]["groups"]
            .as_array()?
            .iter()
            .flat_map(|g| group(g, now))
            .collect(),
    )
}
fn group(g: &Value, now: f64) -> Vec<Window> {
    let Some(name) = g["name"].as_str().filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let group = (name != "Gemini Models").then_some(name);
    g["buckets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let (label, duration) = match b["window"].as_str()? {
                "5h" => (super::FIVE_HOUR, FIVE),
                "weekly" => (super::WEEKLY, WEEK),
                _ => return None,
            };
            let used = b["remaining_fraction"]
                .as_f64()
                .filter(|f| (0.0..=1.).contains(f))
                .map(|f| (1. - f) * 100.);
            Some(Window {
                label: group.map_or_else(|| label.into(), |n| format!("{n} {label}")),
                group: group.map(String::from),
                used,
                reset: epoch(&b["reset_time"]),
                duration: Some(duration),
                observed: Some(now),
                bucket: None,
            })
        })
        .collect()
}
