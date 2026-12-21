mod delivery;
mod slots;
use super::{
    Alert, Mode, Result, State, Store, values,
    watch::{
        balance,
        machine::{self, Metrics},
    },
};
use crate::domain::settings::Values;
type Limit = (&'static str, &'static str, f64);

pub(super) fn scan(mode: Mode, db: &mut Store, old: &State, now: i64) -> Result<()> {
    let cfg = values()?;
    let mut metrics = machine::host();
    let mut top = String::new();
    let mut ticks = std::collections::BTreeMap::new();
    let mut extra = vec![];
    if mode == Mode::Balance {
        let path =
            crate::paths::Paths::from_env().map_err(|e| super::Error::Invalid(e.to_string()))?;
        let mut dir = path.claude.root().join("heavy-slots");
        if !cfg["ORCH_HEAVY_SLOTS_DIR"].is_empty() {
            dir = cfg["ORCH_HEAVY_SLOTS_DIR"].clone().into();
        }
        metrics.insert("slots", balance::slots(&dir).ok().map(f64::from));
        (top, ticks) = balance::trees(&mut metrics, &old.since).unwrap_or_default();
        extra = if db.preview {
            vec![]
        } else {
            slots::take(&dir, now)
                .unwrap_or_else(|_| vec![Alert::start("BALANCE READFAIL slot-events")])
        };
    }
    let snap = Snapshot {
        mode,
        metrics,
        limits: limits(mode, &cfg),
        ratio: cfg["ORCH_ALERT_ESCALATE_RATIO"].parse().unwrap_or(1.5),
        top,
    };
    let (mut state, mut alerts) = step(old, &snap, now);
    state.since.extend(ticks);
    alerts.extend(extra);
    let send = delivery::lines(old, &mut state, &snap, &alerts);
    db.save_with_delivery(mode, state, &alerts, &send, now)
}
struct Snapshot {
    mode: Mode,
    metrics: Metrics,
    limits: Vec<Limit>,
    ratio: f64,
    top: String,
}
fn limits(mode: Mode, cfg: &Values) -> Vec<Limit> {
    let n = |k: &str| cfg[k].parse().unwrap_or_default();
    if mode == Mode::Balance {
        return vec![
            ("load5", "LOAD5", 20.),
            ("slots", "SLOTS", n("ORCH_HEAVY_SLOTS_MAX")),
            ("heavy", "HEAVYWT", 4.),
            ("free", "MEMFREE", 30.),
        ];
    }
    vec![
        ("free", "PRESSURE", n("ORCH_HOST_PRESSURE_MIN_PCT")),
        ("swap", "SWAP", n("ORCH_HOST_SWAP_MAX_MB")),
        ("procs", "PROCS", n("ORCH_HOST_PROCS_MAX")),
        ("files", "FILES", n("ORCH_HOST_FILES_MAX")),
        ("load", "LOAD", n("ORCH_HOST_LOAD_MAX")),
    ]
}
fn detail(label: &str, v: f64) -> String {
    match label {
        "PRESSURE" => format!("{v:.0}% free"),
        "SWAP" => format!("{v:.2}MB"),
        "LOAD" | "LOAD5" => format!("{v:.2}"),
        "MEMFREE" => format!("{v}%"),
        _ => v.to_string(),
    }
}
fn flag(key: &str, v: f64, limit: f64, ratio: f64) -> Option<String> {
    let lower = key == "free";
    if (lower && v >= limit) || (!lower && v <= limit) {
        return None;
    }
    let band = if lower { limit / v } else { v / limit };
    let step = match key {
        "swap" => 1000.,
        "files" => 10000.,
        "load5" => 10.,
        "slots" => return Some(format!("0:{v}")),
        _ => f64::INFINITY,
    };
    Some(format!(
        "{}:{}",
        band.log(ratio).floor(),
        (v / step).floor()
    ))
}
fn step(old: &State, s: &Snapshot, _now: i64) -> (State, Vec<Alert>) {
    let mut next = State {
        seq: old.seq,
        ..State::default()
    };
    let mut labels = vec![];
    let mut missing = vec![];
    for &(key, label, limit) in &s.limits {
        let value = s.metrics.get(key).copied().flatten();
        let Some(v) = value else {
            unavailable(old, &mut next, key, label, &mut labels);
            missing.push(key);
            continue;
        };
        if let Some(level) = flag(key, v, limit, s.ratio) {
            next.active.insert(key.into(), level);
            labels.push(format!("{label}({})", detail(label, v)));
        }
    }
    finish(old, s, next, &labels, &missing)
}
fn finish(
    old: &State,
    s: &Snapshot,
    mut next: State,
    labels: &[String],
    missing: &[&str],
) -> (State, Vec<Alert>) {
    let prefix = s.mode.name().to_uppercase();
    let mut alerts = health(old, &mut next, s.mode, &prefix, missing);
    if old.active != next.active && !labels.is_empty() {
        let suffix = if s.mode == Mode::Balance {
            format!(" top: {}", s.top)
        } else {
            String::new()
        };
        let mut alert = Alert::start(&format!("{prefix} {}{suffix}", labels.join(" ")));
        if s.mode == Mode::Host && next.active.values().any(|v| !v.starts_with("0:")) {
            alert.reason = "danger".into();
        }
        alerts.push(alert);
    }
    if !next.active.is_empty() {
        next.since.insert("pending".into(), 1);
    } else if old.since.contains_key("pending") {
        recover(
            &mut next,
            &mut alerts,
            &prefix,
            s.mode == Mode::Host || missing.is_empty(),
        );
    }
    (next, alerts)
}
fn recover(next: &mut State, alerts: &mut Vec<Alert>, prefix: &str, ready: bool) {
    if ready {
        alerts.push(Alert::clear(&format!("{prefix} RECOVERED")));
    } else {
        next.since.insert("pending".into(), 1);
    }
}
fn unavailable(old: &State, next: &mut State, key: &str, label: &str, labels: &mut Vec<String>) {
    let failures = old.since.get(key).copied().unwrap_or_default();
    next.since.insert(key.into(), (failures + 1).min(3));
    if let Some(level) = old.active.get(key) {
        next.active.insert(key.into(), level.clone());
        labels.push(format!("{label}(unavailable)"));
    }
}
fn health(old: &State, next: &mut State, mode: Mode, prefix: &str, missing: &[&str]) -> Vec<Alert> {
    let grace = if mode == Mode::Host { 1 } else { 3 };
    let reported = missing
        .iter()
        .copied()
        .filter(|k| next.since[*k] >= grace)
        .collect::<Vec<_>>();
    let prior = old
        .since
        .iter()
        .filter(|(k, v)| !k.starts_with("cpu:") && k.as_str() != "pending" && **v >= grace)
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>();
    if reported.len() == prior.len() && reported.iter().all(|s| prior.contains(s)) {
        return vec![];
    }
    if reported.is_empty() {
        return vec![Alert::clear(&format!("{prefix} READFAIL cleared"))];
    }
    vec![Alert::start(&format!(
        "{prefix} READFAIL {}",
        reported.join(" ")
    ))]
}

#[cfg(test)]
mod tests;
