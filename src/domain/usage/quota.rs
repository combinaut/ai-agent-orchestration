use super::{Cache, Provider, alerts::ready};
use crate::domain::settings::{Values, avoidance};
use serde_json::{Value, json};

pub(crate) const POLL_SECONDS: f64 = 120.;

/// Quota policy for a collected set of provider readings.
pub struct Quota {
    pub(super) cache: Cache,
    pub(super) enabled: Vec<Provider>,
    pub(super) gemini: bool,
    pub(super) other: bool,
}

/// A choice for a claimed quota window.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Response {
    /// Avoid the source provider until reset.
    Apply,
    /// Offer the same window after one hour.
    Remind,
    /// Silence the window through reset.
    Dismiss,
}

fn retain(state: &mut Value, key: &str, now: f64) {
    if !state[key].is_object() {
        state[key] = json!({});
    }
    if let Some(map) = state[key].as_object_mut() {
        map.retain(|_, v| v["reset"].as_f64().is_some_and(|r| r > now));
    }
}

impl Quota {
    pub(crate) fn new(cache: &Value, settings: &Values) -> Option<Self> {
        if settings["ORCH_HERDR_QUOTA_POPUP"] == "0" {
            return None;
        }
        let enabled = settings["ORCH_PROVIDERS"]
            .split(',')
            .filter_map(|name| Provider::ALL.into_iter().find(|p| p.name() == name))
            .collect();
        let models = ["ORCH_GEMINI_WORKER_MODEL", "ORCH_GEMINI_SMART_MODEL"]
            .map(|k| settings[k].to_ascii_lowercase());
        Some(Self {
            cache: Cache::parse(cache),
            enabled,
            gemini: models.iter().any(|s| s.starts_with("gemini-")),
            other: models
                .iter()
                .any(|s| s.starts_with("claude-") || s.starts_with("gpt-")),
        })
    }

    /// Records a due poll in the locked state.
    #[must_use]
    pub fn poll(state: &mut Value, now: f64) -> bool {
        if !state.is_object()
            || state["checked_at"]
                .as_f64()
                .is_some_and(|t| (0.0..POLL_SECONDS).contains(&(now - t)))
        {
            return false;
        }
        state["checked_at"] = now.into();
        true
    }

    /// Stages an alert for one socket. Discard the staged state on open failure.
    #[must_use]
    pub fn stage(&self, state: &mut Value, socket: &str, now: f64) -> Option<Value> {
        if !state.is_object() {
            return None;
        }
        retain(state, "active", now);
        retain(state, "windows", now);
        let alert = self.first(state, now)?;
        state["active"][socket] = alert.clone();
        Some(alert)
    }

    /// Claims the current alert once per window across sockets.
    #[must_use]
    pub fn claim(state: &mut Value, socket: &str, alert: &Value, now: f64) -> bool {
        let Some(key) = alert["key"].as_str() else {
            return false;
        };
        if state["active"][socket] != *alert
            || !alert["reset"].as_f64().is_some_and(|r| r > now)
            || !ready(state, key, now)
        {
            return false;
        }
        if !state["windows"].is_object() {
            return false;
        }
        state["windows"][key] = json!({"reset":alert["reset"],"remind_at":null});
        true
    }

    /// Applies a choice only to the active, claimed alert.
    #[must_use]
    pub fn respond(
        state: &mut Value,
        socket: &str,
        alert: &Value,
        action: Response,
        now: f64,
    ) -> bool {
        let Some(key) = alert["key"].as_str() else {
            return false;
        };
        if state["active"][socket] != *alert || !state["windows"][key].is_object() {
            return false;
        }
        if action == Response::Apply && !apply(state, alert, now) {
            return false;
        }
        state["windows"][key]["remind_at"] = if action == Response::Remind {
            (now + 3600.).into()
        } else {
            Value::Null
        };
        if let Some(active) = state["active"].as_object_mut() {
            active.remove(socket);
        }
        true
    }
}

fn apply(state: &mut Value, alert: &Value, now: f64) -> bool {
    let (Some(from), Some(to), Some(reset)) = (
        alert["provider"].as_str(),
        alert["suggestion"].as_str(),
        alert["reset"].as_f64(),
    ) else {
        return false;
    };
    if to.is_empty() || reset <= now || avoidance(state, to, now).is_some() {
        return false;
    }
    let mut saved = json!({});
    for p in Provider::ALL {
        if let Some(until) = avoidance(state, p.name(), now) {
            saved[p.name()] = until.into();
        }
    }
    saved[from] = reset
        .max(avoidance(state, from, now).unwrap_or_default())
        .into();
    state["worker_avoidances"] = saved;
    if let Some(map) = state.as_object_mut() {
        map.remove("worker_preference");
    }
    true
}
