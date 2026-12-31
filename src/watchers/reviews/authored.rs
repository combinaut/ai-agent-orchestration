use super::{Alert, Snapshot, State, Value, conditions};
use crate::external::watch::roster::field;
use serde_json::json;
use std::collections::BTreeSet;

fn ids(v: &Value) -> BTreeSet<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}
fn identity(pr: &Value, kind: &str, detail: &str, bot: &str) -> Value {
    let rows = |key: &str| pr[key]["nodes"].as_array().into_iter().flatten();
    match kind {
        "THREADS" => json!(
            rows("reviewThreads")
                .filter(|t| t["isResolved"] == false)
                .map(|r| field(r, "id"))
                .collect::<BTreeSet<_>>()
        ),
        "APPROVED-OLDHEAD" => json!(
            rows("latestOpinionatedReviews")
                .filter(|r| r["state"] == "APPROVED")
                .map(|r| field(r, "id"))
                .collect::<BTreeSet<_>>()
        ),
        "COPILOT" => rows("reviews")
            .rev()
            .find(|r| r["author"]["login"] == bot)
            .map_or(Value::Null, |r| r["id"].clone()),
        "COMMENTED" => conditions::commented(pr, bot)
            .last()
            .map_or(Value::Null, |r| r["id"].clone()),
        _ => detail
            .strip_prefix(pr["title"].as_str().unwrap_or_default())
            .unwrap_or(detail)
            .into(),
    }
}
fn changed(old: &Value, kind: &str, value: &Value) -> bool {
    match kind {
        "THREADS" => !ids(value).is_subset(&ids(&old["identities"][kind])),
        "COMMENTED" | "COPILOT" => {
            !ids(&old["seen_reviews"]).contains(value.as_str().unwrap_or_default())
        }
        "APPROVED-OLDHEAD" => !ids(value).is_subset(&ids(&old["seen_approvals"])),
        _ => old["identities"][kind] != *value,
    }
}
fn seen(old: &Value, pr: &Value, bot: &str) -> Value {
    let mut known = ids(&old["seen_reviews"]);
    let visible = pr["visible"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["author"]["login"] == bot);
    known.extend(
        visible
            .chain(conditions::commented(pr, bot))
            .map(|r| field(r, "id")),
    );
    json!(known.into_iter().rev().take(1000).collect::<BTreeSet<_>>())
}
pub(super) fn alerts(key: &str, prior: &Value, current: &Value, events: &mut Vec<Alert>) {
    let owner = current["owner"].as_str();
    let moved = owner.is_some() && prior["owner"] != current["owner"];
    for (kind, line) in current["lines"].as_object().into_iter().flatten() {
        let new = changed(prior, kind, &current["identities"][kind]);
        if new && prior["lines"][kind].is_string() {
            events.push(Alert::clear(&format!("{kind} {key} cleared")));
        }
        if new || moved {
            let target = owner.unwrap_or("?");
            let mut a = Alert::start(&line.as_str().unwrap_or_default().replacen(
                key,
                &format!("{key} owner={target}"),
                1,
            ));
            a.owner = owner.map(str::to_owned);
            events.push(a);
        }
    }
    for kind in prior["lines"]
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::keys)
    {
        if current["lines"][kind].is_null() {
            events.push(Alert::clear(&format!("{kind} {key} cleared")));
        }
    }
}
pub(super) fn observe(
    s: &Snapshot,
    next: &mut State,
    events: &mut Vec<Alert>,
    pr: &Value,
    facts: Vec<(String, String)>,
    baseline: bool,
) {
    let key = format!(
        "{}#{}",
        field(&pr["repository"], "nameWithOwner"),
        pr["number"]
    );
    let prior = &next.before["prs"][&key];
    let owner = recipient(s, pr, prior, &key);
    let mut current = snapshot(pr, prior, owner, &key, &s.bot, facts);
    if pr.get("gates").is_some_and(Value::is_null)
        && prior["head"] == pr["headRefOid"]
        && prior["base"] == pr["baseRefName"]
        && prior["lines"]["APPROVED-STACKED"].is_string()
        && current["lines"]["APPROVED-STACKED"].is_string()
    {
        current["lines"]["APPROVED-STACKED"] = prior["lines"]["APPROVED-STACKED"].clone();
        current["identities"]["APPROVED-STACKED"] = prior["identities"]["APPROVED-STACKED"].clone();
        current["gate_checks"] = prior["gate_checks"].clone();
    }
    if baseline {
        alerts(&key, prior, &current, events);
    }
    next.before["prs"][&key] = current;
}
pub(super) fn finish(next: &mut State, old: &State, events: &mut Vec<Alert>, now: i64) {
    if next.before.is_null() {
        next.before = json!({"prs":{}});
    }
    next.before["captured_utc"] = now.into();
    if !old.since.contains_key("baseline") {
        let count = next.before["prs"]
            .as_object()
            .into_iter()
            .flat_map(serde_json::Map::values)
            .filter_map(|r| r["lines"].as_object())
            .map(serde_json::Map::len)
            .sum::<usize>();
        events.push(Alert::start(&format!(
            "PULLS BASELINE [{count} active lines]"
        )));
    }
}
fn snapshot(
    pr: &Value,
    prior: &Value,
    owner: Option<&str>,
    key: &str,
    bot: &str,
    facts: Vec<(String, String)>,
) -> Value {
    let mut approvals = ids(&prior["seen_approvals"]);
    let mut current = json!({"id":pr["id"],"title":pr["title"],"head":pr["headRefOid"],"base":pr["baseRefName"],"owner":owner,"lines":{},"identities":{},"seen_reviews":seen(prior,pr,bot),"gate_checks":pr["gates"],"check_failures":[]});
    for (kind, detail) in facts {
        let value = identity(pr, &kind, &detail, bot);
        if kind == "APPROVED-OLDHEAD" {
            approvals.extend(ids(&value));
        }
        if kind == "RED" {
            current["check_failures"] = json!(
                value
                    .as_str()
                    .unwrap_or_default()
                    .trim_matches([' ', '[', ']'])
                    .split(',')
                    .collect::<Vec<_>>()
            );
        }
        current["identities"][&kind] = value;
        current["lines"][&kind] = format!("{kind} {key} {detail}").into();
    }
    current["seen_approvals"] = json!(
        approvals
            .into_iter()
            .rev()
            .take(1000)
            .collect::<BTreeSet<_>>()
    );
    current
}
fn recipient<'a>(s: &'a Snapshot, pr: &Value, prior: &'a Value, key: &str) -> Option<&'a str> {
    let branch = format!(
        "{}:{}",
        field(&pr["headRepository"], "nameWithOwner").to_lowercase(),
        field(pr, "headRefName")
    );
    s.scope
        .owners
        .get(&key.to_lowercase())
        .or_else(|| s.scope.owners.get(&branch))
        .map(String::as_str)
        .or_else(|| prior["owner"].as_str())
}
