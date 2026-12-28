use super::{Alert, Mode, Snapshot, State, detail};
use serde_json::json;
pub(super) fn lines(old: &State, next: &mut State, s: &Snapshot, alerts: &[Alert]) -> Vec<Alert> {
    let prefix = s.mode.name().to_uppercase();
    let mut send = passthrough(alerts);
    for &(key, label, _) in &s.limits {
        let current = s.metrics.get(key).copied().flatten();
        let previous = old.before["last_good"][key].as_f64();
        if let Some(v) = current.or(previous) {
            next.before["last_good"][key] = json!(v);
        }
        let prior = old.active.get(key);
        if !next.active.contains_key(key)
            && prior.is_some()
            && let Some(value) = previous
        {
            send.push(Alert::clear(&format!(
                "{prefix} {label} {}",
                detail(label, value)
            )));
        }
        let Some(level) = next.active.get(key) else {
            continue;
        };
        let danger = s.mode == Mode::Host && !level.starts_with("0:");
        if prior.is_some_and(|p| !danger || !p.starts_with("0:")) {
            continue;
        }
        let Some(v) = current else { continue };
        let mut a = Alert::start(&format!("{prefix} {label} {}", detail(label, v)));
        if danger {
            a.reason = "danger".into();
        }
        send.push(a);
    }
    send
}

fn passthrough(alerts: &[Alert]) -> Vec<Alert> {
    alerts
        .iter()
        .filter(|a| a.text.starts_with("SLOT ") || a.text.contains(" READFAIL "))
        .cloned()
        .collect()
}
