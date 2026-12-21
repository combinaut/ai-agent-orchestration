mod rollouts;
use super::{
    Paths, Result, values,
    watch::{self, quota},
};
use serde_json::{Value, json};
use std::{path::Path, time::SystemTime};

pub(super) fn scan(paths: &Paths, now: i64) -> Result<()> {
    if values()?["ORCH_HERDR_USAGE_AUTO_REFRESH"] == "0" {
        return Ok(());
    }
    let root = paths.claude.root();
    let dir = root.join("coordinator");
    let _lock = watch::lock(&dir, "usage-cache")?;
    let cache = dir.join("usage-cache.json");
    let mut data = if cache.try_exists()? {
        serde_json::from_str(&watch::read(&cache, 1024 * 1024)?)?
    } else {
        json!({"limits":{}})
    };
    let readings = watch::batch(&root.join("context-usage"), "usage")?
        .iter()
        .filter_map(|p| sample(p, now))
        .collect::<Vec<_>>();
    data["limits"]["claude"] = claude(&readings);
    if let Some(result) = quota::codex() {
        data["limits"]["codex"] = codex(&result, now);
    } else {
        let fallback = rollouts::limits(paths, now);
        if !fallback.is_empty() {
            data["limits"]["codex"] = Value::Array(fallback);
        }
    }
    let age = now.saturating_sub(data["gemini_probed_at"].as_i64().unwrap_or_default());
    if !(0..300).contains(&age) {
        data["gemini_probed_at"] = now.into();
        if let Some(groups) = quota::gemini() {
            data["limits"]["gemini"] = gemini(&groups, now);
        }
    }
    persist(&cache, data, now)
}
fn persist(cache: &Path, mut data: Value, now: i64) -> Result<()> {
    for key in ["codex", "gemini"] {
        let Some(rows) = data["limits"][key].as_array_mut() else {
            continue;
        };
        rows.retain(|row| {
            row["observed"]
                .as_i64()
                .is_some_and(|at| (0..=21600).contains(&now.saturating_sub(at)))
        });
    }
    let bytes = serde_json::to_vec(&data)?;
    if bytes.len() > 1024 * 1024 {
        return Err(super::Error::Invalid("usage cache exceeds 1 MiB".into()));
    }
    watch::atomic(cache, &bytes)
}
fn sample(path: &Path, now: i64) -> Option<(i64, Value)> {
    let when = path
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?;
    let stamp = i64::try_from(when.as_secs()).ok()?;
    if !(0..=21600).contains(&(now - stamp)) {
        return None;
    }
    Some((
        stamp,
        serde_json::from_str(&watch::read(path, 65536).ok()?).ok()?,
    ))
}
fn window(
    label: &str,
    used: Option<f64>,
    reset: &Value,
    duration: Option<i64>,
    observed: i64,
) -> Value {
    let used = used.filter(|v| (0.0..=100.).contains(v));
    let reset = reset.as_i64().or_else(|| {
        reset
            .as_str()?
            .parse::<jiff::Timestamp>()
            .ok()
            .map(jiff::Timestamp::as_second)
    });
    json!({"label":label,"used":used,"reset":reset,"duration":duration,"observed":observed,"bucket_id":null,"quota_group":null})
}
fn claude(rows: &[(i64, Value)]) -> Value {
    let mut limits = vec![];
    for (prefix, label, duration) in [
        ("five_hour", "5-hour", Some(18000)),
        ("seven_day", "Weekly", Some(604_800)),
        ("spend_limit", "Gateway spend", None),
    ] {
        let percent = format!("{prefix}_pct");
        let reset = format!("{prefix}_resets_at");
        let samples = rows.iter().filter_map(|(stamp, data)| {
            Some((data[&reset].as_i64(), data[&percent].as_f64()?, *stamp))
        });
        let latest =
            samples.max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        if let Some((reset, used, stamp)) = latest {
            limits.push(window(label, Some(used), &json!(reset), duration, stamp));
        } else if prefix == "seven_day" {
            limits.push(json!({"label":"Weekly"}));
        }
    }
    Value::Array(limits)
}
fn codex(report: &Value, now: i64) -> Value {
    let mut limits = vec![];
    if let Some(groups) = report["rateLimitsByLimitId"]
        .as_object()
        .filter(|g| !g.is_empty())
    {
        for (name, group) in groups.iter().take(100) {
            limits.extend(bucket(name, group, now));
        }
    } else {
        limits.extend(bucket("codex", &report["rateLimits"], now));
    }
    Value::Array(limits)
}
fn bucket(id: &str, group: &Value, now: i64) -> Vec<Value> {
    let mut limits = vec![];
    for key in ["primary", "secondary"] {
        let entry = &group[key];
        let Some(minutes) = entry["windowDurationMins"]
            .as_i64()
            .filter(|n| (1..=525_600).contains(n))
        else {
            continue;
        };
        let mut label = match minutes {
            300 => "5-hour".into(),
            10080 => "Weekly".into(),
            _ => format!("{minutes}-minute"),
        };
        if id != "codex" {
            label = format!("{} {label}", group["limitName"].as_str().unwrap_or(id));
        }
        let mut limit = window(
            &label,
            entry["usedPercent"].as_f64(),
            &entry["resetsAt"],
            Some(minutes * 60),
            now,
        );
        if id != "codex" {
            limit["bucket_id"] = id.into();
        }
        limits.push(limit);
    }
    limits
}
fn gemini(groups: &Value, now: i64) -> Value {
    let mut limits = vec![];
    for group in groups.as_array().into_iter().flatten().take(100) {
        let Some(name) = group["name"].as_str() else {
            continue;
        };
        limits.extend(
            group["buckets"]
                .as_array()
                .into_iter()
                .flatten()
                .take(20)
                .filter_map(|v| gemini_window(name, v, now)),
        );
    }
    Value::Array(limits)
}
fn gemini_window(name: &str, v: &Value, now: i64) -> Option<Value> {
    let (label, duration) = match v["window"].as_str()? {
        "5h" => ("5-hour", 18000),
        "weekly" => ("Weekly", 604_800),
        _ => return None,
    };
    let used = v["remaining_fraction"].as_f64().map(|v| (1. - v) * 100.);
    let mut limit = window(label, used, &v["reset_time"], Some(duration), now);
    if name != "Gemini Models" {
        limit["label"] = format!("{name} {label}").into();
        limit["quota_group"] = name.into();
    }
    Some(limit)
}
