use super::{Alert, BTreeMap, State, Status};
use crate::domain::todo::target::{Link, parse};
use crate::{
    domain::reviews::github::{Gh, Request, Time},
    external::github,
};
use serde_json::Value;
fn lookup(client: &impl Gh, link: &Link, end: Time) -> Option<&'static str> {
    let args = ["api".into(), link.endpoint.clone()];
    let response = client
        .invoke(&Request {
            args: &args,
            input: None,
            caller: "orch-watch",
            deadline: end,
            base: 60.,
            jitter: github::jitter(1., 5.),
        })
        .ok()?;
    if response.code != 0 {
        return None;
    }
    let data: Value = serde_json::from_slice(&response.stdout).ok()?;
    if data["merged"] == true || data["merged_at"].is_string() {
        return Some("merged");
    }
    match data["state"].as_str()? {
        "closed" => Some("closed"),
        "open" => Some("open"),
        _ => None,
    }
}
pub(super) fn refresh(
    old: &State,
    next: &mut State,
    now: i64,
    data: &Value,
    rows: &BTreeMap<String, Status>,
) -> Vec<Alert> {
    let links = eligible(next, now, data, rows);
    let mut due = links
        .iter()
        .map(|(id, l)| {
            (
                old.since
                    .get(&format!("checked:{id}"))
                    .copied()
                    .unwrap_or_default(),
                id,
                l,
            )
        })
        .collect::<Vec<_>>();
    due.sort_by_key(|(at, _, _)| *at);
    let mut results = BTreeMap::new();
    let end = github::now().after(10.);
    if !due.is_empty()
        && let Ok(client) = github::Client::new()
    {
        results = probe(&client, &due, now, end);
    }
    apply(old, next, now, due, &results, data)
}
fn apply(
    old: &State,
    next: &mut State,
    now: i64,
    due: Vec<(i64, &String, &Link)>,
    results: &BTreeMap<String, Option<&str>>,
    data: &Value,
) -> Vec<Alert> {
    let mut alerts = vec![];
    for (at, id, link) in due {
        let value = results.get(&link.url);
        let checked = if value.is_some() { now } else { at };
        next.since.insert(format!("checked:{id}"), checked);
        let key = format!("closed:{id}");
        let prior = old.since.contains_key(&key) || data["closed_links"][id] == link.url;
        let status = value.copied().flatten();
        if value.is_some() {
            next.before["links"][&link.url] =
                serde_json::json!({"state":status.unwrap_or("unknown"),"at":checked});
        }
        if prior && status == Some("open") {
            next.since.insert(format!("reopen:{id}"), now);
        }
        if status == Some("open") || (!prior && status.is_none()) {
            continue;
        }
        next.before["closed_links"][id] = link.url.clone().into();
        next.since.insert(key, now);
        if !prior {
            alerts.push(closed(id, link, status.unwrap_or("closed")));
        }
    }
    alerts
}
fn probe(
    client: &impl Gh,
    due: &[(i64, &String, &Link)],
    now: i64,
    end: Time,
) -> BTreeMap<String, Option<&'static str>> {
    let mut results = BTreeMap::new();
    for (at, _, link) in due {
        if results.len() >= 5 || end.left(github::now()) <= 2. {
            break;
        }
        if now - at < 300 || results.contains_key(&link.url) {
            continue;
        }
        results.insert(link.url.clone(), lookup(client, link, end));
    }
    results
}
fn closed(id: &str, link: &Link, reason: &str) -> Alert {
    let (source, text) = id.split_once('\0').unwrap_or_default();
    let name = source
        .trim_end_matches(".md")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_");
    Alert::start(&format!(
        "TODO AUTO-CLOSED {name}: {text} ({} {reason})",
        link.url
    ))
}
fn eligible(
    next: &mut State,
    now: i64,
    data: &Value,
    rows: &BTreeMap<String, Status>,
) -> BTreeMap<String, Link> {
    let mut links = BTreeMap::new();
    for (id, text) in &next.active {
        let Some(link) = parse(text) else {
            continue;
        };
        let source = id.split_once('\0').map_or("", |v| v.0);
        if !super::inactive(next, id)
            && !next.since.contains_key(&format!("hidden:{id}"))
            && matches!(rows.get(source), Some(Status::Active(_)))
        {
            links.insert(id.clone(), link);
        } else if !data["closed_links"][id].is_null() {
            next.since.insert(format!("closed:{id}"), now);
        }
    }
    links
}
#[cfg(test)]
mod tests;
