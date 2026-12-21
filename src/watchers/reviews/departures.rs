use super::{Alert, Mode, Poll, Result, Snapshot, State, Value, authored, for_page};
use serde_json::json;
use std::collections::BTreeSet;
pub(super) fn collect(poll: &mut Poll, s: &mut Snapshot, old: &State) -> Result<()> {
    if s.mode == Mode::Prs {
        let missing = old
            .active
            .keys()
            .filter_map(|k| k.strip_prefix("id:"))
            .filter(|id| !s.rows.contains_key(*id));
        let mut rows = vec![];
        for id in missing.take(1000) {
            rows.push(poll.departed(id)?);
        }
        return for_page(&mut s.rows, rows);
    }
    let end = poll.limit_departures();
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
    poll.resume(end);
    Ok(())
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
