use super::{Alert, Error, Mode, Poll, Result, Snapshot, State, Value, authored, conditions};
use serde_json::json;
use std::collections::BTreeSet;
pub(super) fn collect(poll: &mut Poll, s: &mut Snapshot, old: &State) {
    let end = poll.limit_departures();
    if s.mode == Mode::Prs {
        review(s, old, |id| {
            poll.can_read(super::github::now())
                .then(|| poll.departed(id))
        });
    } else {
        pulls(poll, s, old);
    }
    poll.resume(end);
}
fn pulls(poll: &mut Poll, s: &mut Snapshot, old: &State) {
    let present = s.rows.values().map(key).collect::<BTreeSet<_>>();
    let mut missing = old.before["prs"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| !present.contains(*k))
        .collect::<Vec<_>>();
    missing.sort_by_key(|(k, v)| (v["departure_reads"].as_u64().unwrap_or_default(), *k));
    for (i, (k, v)) in missing.into_iter().enumerate() {
        probe(poll, s, k, v, i);
    }
}
pub(super) fn key(row: &Value) -> String {
    format!(
        "{}#{}",
        row["repository"]["nameWithOwner"]
            .as_str()
            .unwrap_or_default(),
        row["number"]
    )
}
fn probe(poll: &mut Poll, s: &mut Snapshot, k: &str, v: &Value, i: usize) {
    let repo = k.split_once('#').map_or("", |(r, _)| r);
    let watched = s
        .scope
        .queries
        .iter()
        .flat_map(|q| q.split_whitespace())
        .any(|t| t.eq_ignore_ascii_case(&format!("repo:{repo}")));
    let marker = format!("departure:{k}");
    if !watched {
        s.local.insert(marker.clone(), "UNWATCHED".into());
    }
    if i >= 10 {
        if watched && v["misses"].as_u64().unwrap_or_default() > 0 {
            s.local.insert(format!("failed:pr:{k}"), "deferred".into());
        }
        return;
    }
    match poll.status(k) {
        Ok(state) if watched || state != "OPEN" => {
            s.local.insert(marker, state.into());
        }
        Err(error) if watched => {
            s.local.insert(marker, "FAILED".into());
            s.local.insert(format!("failed:pr:{k}"), error.to_string());
        }
        _ => {}
    }
}
pub(super) fn apply(s: &Snapshot, state: &mut State, events: &mut Vec<Alert>) {
    for (k, status) in &s.local {
        let Some(key) = k.strip_prefix("departure:") else {
            continue;
        };
        let old = &mut state.before["prs"][key];
        if matches!(status.as_str(), "OPEN" | "FAILED") {
            old["departure_reads"] = json!(
                old["departure_reads"]
                    .as_u64()
                    .unwrap_or_default()
                    .saturating_add(1)
            );
            old["misses"] = json!(if status == "OPEN" {
                0
            } else {
                old["misses"].as_u64().unwrap_or_default().saturating_add(1)
            });
            continue;
        }
        authored::alerts(key, old, &Value::Null, events);
        if status != "UNWATCHED" {
            let owner = old["owner"].as_str();
            let mut a = Alert::start(&format!(
                "{status} {key} owner={} {}",
                owner.unwrap_or("?"),
                old["title"].as_str().unwrap_or_default()
            ));
            a.owner = owner.map(str::to_owned);
            events.push(a);
        }
        if let Some(map) = state.before["prs"].as_object_mut() {
            map.remove(key);
        }
    }
}

fn review(s: &mut Snapshot, old: &State, mut read: impl FnMut(&str) -> Option<Result<Value>>) {
    let mut missing = old
        .active
        .keys()
        .filter_map(|k| Some((k, k.strip_prefix("id:")?)))
        .filter(|(_, id)| !s.rows.contains_key(*id))
        .collect::<Vec<_>>();
    missing.sort_by_key(|(key, _)| old.since.get(*key));
    for (key, id) in missing.into_iter().take(10) {
        let Some(result) = read(id) else { break };
        match result.and_then(|row| validate(row, id, &s.bot)) {
            Ok(row) => {
                s.local.insert(key.clone(), String::new());
                s.rows.insert(id.into(), row);
            }
            Err(e) => {
                s.local.insert(key.clone(), e.to_string());
            }
        }
    }
}

fn validate(row: Value, id: &str, bot: &str) -> Result<Value> {
    if row["id"] != id {
        return Err(Error::Invalid("departure id mismatch".into()));
    }
    conditions::facts(&row, Mode::Prs, bot)?;
    Ok(row)
}

pub(super) fn retain(
    s: &Snapshot,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
    now: i64,
) {
    for (key, value) in &old.active {
        let Some(id) = key.strip_prefix("id:") else {
            continue;
        };
        if s.local.contains_key(key) && next.active.contains_key(key) {
            next.since.insert(key.clone(), now);
        }
        if s.rows.contains_key(id) {
            continue;
        }
        if let Some(last) = old.since.get(key) {
            next.since.insert(key.clone(), *last);
        }
        let Some(error) = s.local.get(key) else {
            next.active.insert(key.clone(), value.clone());
            continue;
        };
        alerts.push(Alert::start(&format!("READFAIL departure {id}: {error}")));
        let misses = misses(value, error);
        if misses >= 5 {
            next.since.remove(key);
            alerts.push(Alert::clear(&format!(
                "cleared: {id} (no longer requesting you)"
            )));
            continue;
        }
        next.active.insert(key.clone(), misses.to_string());
        next.since.insert(key.clone(), now);
    }
}

fn misses(value: &str, error: &str) -> u8 {
    let prior = value.parse::<u8>().unwrap_or_default();
    prior.saturating_add(u8::from(error.contains("Could not resolve to a")))
}
#[cfg(test)]
mod tests;
