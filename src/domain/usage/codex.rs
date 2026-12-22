use super::{FRESH, Window, samples::percent, window::epoch};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn live(data: &Value, now: f64) -> Vec<Window> {
    let Some(map) = data["rateLimitsByLimitId"]
        .as_object()
        .filter(|m| !m.is_empty())
    else {
        return bucket("codex", &data["rateLimits"], now, false);
    };
    map.iter()
        .flat_map(|(id, b)| bucket(id, b, now, false))
        .collect()
}

fn bucket(id: &str, b: &Value, now: f64, rollout: bool) -> Vec<Window> {
    let [name, span, used, reset] = if rollout {
        ["limit_name", "window_minutes", "used_percent", "resets_at"]
    } else {
        ["limitName", "windowDurationMins", "usedPercent", "resetsAt"]
    };
    let name = b[name].as_str().filter(|s| !s.is_empty()).unwrap_or(id);
    let prefix = if id == "codex" {
        String::new()
    } else {
        format!("{name} ")
    };
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|key| {
            let v = &b[key];
            let mins = v[span].as_f64().filter(|m| *m > 0. && *m <= 525_600.)?;
            let label = match mins {
                300. => super::FIVE_HOUR.into(),
                10080. => super::WEEKLY.into(),
                m => format!("{}-minute", percent(m)),
            };
            Some(Window {
                label: format!("{prefix}{label}"),
                used: v[used].as_f64().filter(|p| (0.0..=100.).contains(p)),
                reset: epoch(&v[reset]),
                duration: Some(mins * 60.),
                observed: Some(now),
                bucket: (id != "codex").then(|| id.into()),
                group: None,
            })
        })
        .collect()
}

#[derive(Default)]
pub(crate) struct Rollouts(BTreeMap<String, (f64, Value)>);
impl Rollouts {
    pub(crate) fn record(&mut self, row: &[u8], now: f64) {
        let Ok(event) = serde_json::from_slice::<Value>(row) else {
            return;
        };
        let payload = &event["payload"];
        let rates = &payload["rate_limits"];
        if payload["type"] != "token_count" || !rates.is_object() {
            return;
        }
        let Some(at) = epoch(&event["timestamp"]).filter(|t| (0.0..=FRESH).contains(&(now - t)))
        else {
            return;
        };
        let id = rates["limit_id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("codex");
        if self.0.get(id).is_none_or(|(t, _)| *t < at) {
            self.0.insert(id.into(), (at, rates.clone()));
        }
    }
    pub(super) fn limits(self) -> Vec<Window> {
        self.0
            .into_iter()
            .flat_map(|(id, (at, b))| bucket(&id, &b, at, true))
            .collect()
    }
}

pub(super) fn merge(first: Vec<Window>, second: Vec<Window>, now: f64, live: bool) -> Vec<Window> {
    let mut result = Vec::<Window>::new();
    let mut index = BTreeMap::new();
    for w in first.into_iter().chain(second) {
        if !live && !w.current(now) {
            continue;
        }
        let key = (w.bucket.clone(), w.duration.map(f64::to_bits));
        let slot = *index.entry(key).or_insert(result.len());
        let Some(old) = result.get_mut(slot) else {
            result.push(w);
            continue;
        };
        let replace = if live {
            w.used.is_some() && w.reset.is_some_and(|r| r > now)
        } else {
            w.observed > old.observed
        };
        if replace {
            *old = w;
        }
    }
    result
}
