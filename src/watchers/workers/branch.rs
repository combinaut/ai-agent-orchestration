use super::{
    Agent, Alert, Result, Roster, Snapshot, State, Values,
    watch::branch::{self, Open},
};
use crate::{external::github, watchers::Error};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub(super) type Checks = BTreeMap<String, Option<Open>>;
fn threshold(cfg: &Values) -> i64 {
    cfg.get("ORCH_WORKER_IDLE_S")
        .and_then(|s| s.parse().ok())
        .unwrap_or(7200)
}
fn key(row: &Agent) -> String {
    format!(
        "idle:{}:{}",
        row.key(),
        row.owner.as_deref().unwrap_or_default()
    )
}
fn due(old: &State, row: &Agent, now: i64, limit: i64) -> Option<i64> {
    if row.leader() || row.owner.is_none() || !matches!(row.status.as_str(), "idle" | "done") {
        return None;
    }
    let id = key(row);
    let last = old
        .since
        .get(&format!("checked:{id}"))
        .copied()
        .unwrap_or(i64::MIN);
    let overdue =
        old.since.get(&id).is_some_and(|at| now - at > limit) && !old.active.contains_key(&id);
    (now.saturating_sub(last) >= 600 && (overdue || row.status == "done")).then_some(last)
}
pub(super) fn collect(old: &State, roster: &Roster, cfg: &Values, now: i64) -> Result<Checks> {
    let mut due = roster
        .rows
        .iter()
        .filter_map(|r| due(old, r, now, threshold(cfg)).map(|at| (at, r)))
        .collect::<Vec<_>>();
    if due.is_empty() {
        return Ok(Checks::new());
    }
    due.sort_by_key(|(at, _)| *at);
    let end = github::now().after(30.);
    let until = Instant::now() + Duration::from_secs(30);
    let client = github::Client::new().map_err(|e| Error::Invalid(e.to_string()))?;
    let mut checks = Checks::new();
    for (_, row) in due.into_iter().take(3) {
        if Instant::now() >= until {
            break;
        }
        checks.insert(
            row.pane.clone(),
            branch::check(&row.cwd, &client, end, until),
        );
    }
    Ok(checks)
}
pub(super) fn observe(
    r: &Agent,
    s: &Snapshot,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
    now: i64,
) {
    if r.leader() {
        return;
    }
    if !s.roster.owners_known
        || !matches!(
            r.status.as_str(),
            "working" | "idle" | "done" | "blocked" | "error" | "waiting"
        )
    {
        retain(r, old, next);
        return;
    }
    if r.owner.is_none() || !matches!(r.status.as_str(), "idle" | "done") {
        return;
    }
    let id = key(r);
    let start = old.since.get(&id).copied().unwrap_or(now);
    next.since.insert(id.clone(), start);
    let checked = format!("checked:{id}");
    let reading = s.checks.get(&r.pane);
    if reading.is_some() {
        next.since.insert(checked, now);
    } else if let Some(last) = old.since.get(&checked) {
        next.since.insert(checked, *last);
    }
    let result = reading.copied().flatten();
    let late = now - start > threshold(&s.cfg);
    fire(r, old, next, alerts, result, late);
}
fn fire(
    r: &Agent,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
    result: Option<Open>,
    due: bool,
) {
    let Some(owner) = &r.owner else { return };
    let id = key(r);
    let reviewing = format!("review:{}", r.key());
    if result.map_or_else(
        || old.active.contains_key(&reviewing) && old.since.contains_key(&id),
        |v| v.requested,
    ) {
        record(
            &reviewing,
            format!("WORKER REVIEW {} owner={owner} waiting on review", r.pane),
            None,
            old,
            next,
            alerts,
        );
    }
    if old.active.contains_key(&id) || (due && result.is_some_and(|v| !v.any)) {
        record(
            &id,
            format!("WORKER IDLE {} owner={owner}", r.pane),
            Some(owner.clone()),
            old,
            next,
            alerts,
        );
    }
}
fn record(
    id: &str,
    line: String,
    owner: Option<String>,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
) {
    if old.active.get(id) != Some(&line) {
        alerts.push(Alert {
            owner,
            ..Alert::start(&line)
        });
    }
    next.active.insert(id.into(), line);
}
fn retain(row: &Agent, old: &State, next: &mut State) {
    let prefix = format!("idle:{}:", row.key());
    for (key, value) in old.since.iter().filter(|(k, _)| k.starts_with(&prefix)) {
        next.since.insert(key.clone(), *value);
        if let Some(line) = old.active.get(key) {
            next.active.insert(key.clone(), line.clone());
        }
    }
}

#[test]
fn unchecked_workers_precede_due_rechecks() {
    let row = Agent {
        pane: "p".into(),
        owner: Some("a".into()),
        status: "done".into(),
        ..Default::default()
    };
    let mut old = State::default();
    let first = due(&old, &row, 1000, 7200).unwrap();
    old.since.insert(format!("checked:{}", key(&row)), 300);
    assert!(first < due(&old, &row, 1000, 7200).unwrap());
}
