use super::{Bucket, classify, field, nodes, requested, tracked};
use serde_json::{Value, json};
use std::cmp::Reverse;
fn kind(entry: &Value) -> &'static str {
    match classify(
        entry["draft"] == true,
        entry["conflict"].as_bool(),
        &entry["ci"],
    ) {
        Bucket::Ready => "ready",
        Bucket::Draft => "draft",
        Bucket::Unknown => "merge state unknown",
        Bucket::Conflict => "conflicting",
        Bucket::Running => "waiting on CI",
        Bucket::Failed => "CI failing",
    }
}
fn ready(entry: &Value) -> bool {
    entry["draft"] == false && (entry["ci"].is_null() || entry["ci"] == "SUCCESS")
}
fn changed(was: &Value, now: &Value) -> bool {
    !ready(was) || was["sha"] != now["sha"]
}
fn ci(entry: &Value) -> String {
    match field(entry, "ci") {
        "SUCCESS" => "CI green".into(),
        "FAILURE" | "ERROR" => "CI failing".into(),
        "PENDING" | "EXPECTED" => "CI running".into(),
        "" => "CI cleared".into(),
        s => format!("CI {s}"),
    }
}
fn merge(was: &Value, now: &mut Value, parts: &mut Vec<String>) -> bool {
    let last = was["conflict"]
        .as_bool()
        .or_else(|| was["last_conflict"].as_bool());
    let Some(current) = now["conflict"].as_bool() else {
        if last.is_some() {
            now["last_conflict"] = json!(last);
        }
        if ready(now) && (was["pending_ready"] == true || changed(was, now) || last != Some(false))
        {
            now["pending_ready"] = json!(true);
        }
        return false;
    };
    if !current && was["pending_ready"] == true && ready(now) {
        parts.push("now ready for review".into());
        return true;
    }
    match (last, current) {
        (Some(true), false) => parts.push("conflicts cleared".into()),
        (None, false) => parts.push("merge state known".into()),
        (None | Some(false), true) => parts.push("now conflicts".into()),
        _ => (),
    }
    false
}
pub(crate) fn event(url: &str, was: &Value, now: &mut Value) -> Option<String> {
    let title = field(now, "title").to_owned();
    if was.is_null() {
        return Some(format!(
            "new: {url} — {title} by {} ({})",
            field(now, "author"),
            kind(now)
        ));
    }
    let mut parts = details(was, now);
    let again = was["requested"] != true && now["requested"] == true;
    if again {
        parts.push("review requested again".into());
    }
    if was["ci"] != now["ci"] {
        parts.push(ci(now));
    }
    let deferred = merge(was, now, &mut parts);
    if parts.is_empty() {
        return None;
    }
    let actionable = ready(now)
        && now["conflict"] == false
        && (again || deferred || changed(was, now) || was["conflict"] != false);
    let prefix = if actionable { "ready" } else { "changed" };
    Some(format!("{prefix}: {url} — {title}: {}", parts.join(", ")))
}
pub(crate) fn missing<'a>(before: &'a Value, after: &Value) -> Vec<(&'a String, &'a Value)> {
    let mut entries = before
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(url, _)| after[*url].is_null())
        .collect::<Vec<_>>();
    entries.sort_by_key(|(url, v)| (Reverse(v["misses"].as_u64().unwrap_or(0)), *url));
    entries
}
pub(crate) fn departure(pr: &Value, me: &str, ledger: &Value) -> Option<&'static str> {
    match field(pr, "state") {
        "CLOSED" => Some("closed"),
        "MERGED" => Some("merged"),
        "OPEN"
            if requested(pr, me)
                || nodes(pr, "reviewRequests")
                    .iter()
                    .any(|n| n["requestedReviewer"]["slug"].is_string()) =>
        {
            Some("requested")
        }
        "OPEN" if !tracked(pr, ledger) => Some("cleared"),
        _ => None,
    }
}
pub(crate) fn counts(after: &Value) -> String {
    let all = after
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::values);
    let actionable = all.clone().filter(|v| kind(v) == "ready").count();
    format!("now: {actionable} actionable, {} total", all.count())
}
#[test]
fn readiness_survives_unknown() {
    let was = json!({"title":"T","draft":true,"conflict":false});
    let mut next = json!({"title":"T","draft":false,"conflict":null});
    assert!(event("u", &was, &mut next).unwrap().starts_with("changed:"));
    let mut known = json!({"title":"T","draft":false,"conflict":false});
    assert_eq!(
        event("u", &next, &mut known).unwrap(),
        "ready: u — T: now ready for review"
    );
}

fn details(was: &Value, now: &Value) -> Vec<String> {
    let mut parts = vec![];
    if was["draft"] != now["draft"] {
        parts.push(
            if now["draft"] == true {
                "back to draft"
            } else {
                "now ready for review"
            }
            .into(),
        );
    }
    let sha = field(now, "sha");
    if !field(was, "sha").is_empty() && !sha.is_empty() && was["sha"] != sha {
        parts.push(format!(
            "new commits ({})",
            sha.chars().take(7).collect::<String>()
        ));
    }
    parts
}
