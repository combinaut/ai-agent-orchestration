pub(crate) mod display;
pub(crate) mod ledger;
pub(crate) mod queue;
pub(crate) mod watch;
use super::gate::field;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::{cmp::Reverse, collections::HashSet};
pub(crate) fn hash(input: &str) -> String {
    hex::encode(Sha1::digest(input))
}
pub(crate) fn nodes<'a>(pr: &'a Value, key: &str) -> &'a [Value] {
    pr[key]["nodes"].as_array().map_or(&[], Vec::as_slice)
}
pub(crate) fn repo(pr: &Value) -> &str {
    field(&pr["repository"], "nameWithOwner")
}
fn previous(pr: &Value) -> &str {
    nodes(pr, "myReviews")
        .last()
        .map_or("", |n| field(&n["commit"], "oid"))
}
fn mine(node: &Value, login: &str) -> bool {
    field(&node["requestedReviewer"], "login").eq_ignore_ascii_case(login)
}
fn requested(pr: &Value, login: &str) -> bool {
    nodes(pr, "reviewRequests").iter().any(|n| mine(n, login))
}
pub(crate) fn tracked(pr: &Value, ledger: &Value) -> bool {
    let sha = field(pr, "headRefOid");
    let heads = ledger::heads(&ledger[field(pr, "url")]);
    let state = heads.get(sha).map_or("", |v| field(v, "state"));
    if matches!(state, "pending" | "retry" | "blocked") {
        return true;
    }
    if state == "done" {
        return false;
    }
    let last = previous(pr);
    !last.is_empty() && last != sha
        || !sha.is_empty() && heads.values().any(|r| r["state"] == "done")
}
pub(crate) fn select(
    requests: Vec<Value>,
    reviewed: Vec<Value>,
    ledger: &Value,
    login: &str,
) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut entries = requests
        .into_iter()
        .chain(reviewed.into_iter().filter(|p| tracked(p, ledger)))
        .filter(|pr| {
            let title = field(pr, "title");
            seen.insert(field(pr, "url").to_owned())
                && !title.starts_with("Automatic Update of README")
                && !title.starts_with("Changes by create-pull-request")
                && !field(&pr["author"], "login").eq_ignore_ascii_case(login)
        })
        .collect::<Vec<_>>();
    entries.sort_by_cached_key(|p| (repo(p).to_owned(), Reverse(p["number"].as_u64())));
    entries
}
fn author(pr: &Value) -> String {
    let a = &pr["author"];
    let name = field(a, "login");
    if a["__typename"] == "Bot"
        || matches!(
            name.to_lowercase().as_str(),
            "copilot-pull-request-reviewer" | "copilot" | "github-actions"
        )
    {
        return format!("{name} (bot)");
    }
    if name.is_empty() {
        "unknown".into()
    } else {
        name.into()
    }
}
fn ci(pr: &Value) -> &Value {
    &pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"]
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Bucket {
    Ready,
    Unknown,
    Running,
    Failed,
    Conflict,
    Draft,
}
pub(crate) fn bucket(pr: &Value) -> Bucket {
    classify(
        pr["isDraft"] == true,
        match field(pr, "mergeable") {
            "UNKNOWN" => None,
            "CONFLICTING" => Some(true),
            _ => Some(false),
        },
        ci(pr),
    )
}
fn classify(draft: bool, conflict: Option<bool>, ci: &Value) -> Bucket {
    match (draft, conflict, ci.as_str()) {
        (true, _, _) => Bucket::Draft,
        (_, None, _) => Bucket::Unknown,
        (_, Some(true), _) => Bucket::Conflict,
        (_, _, Some("ERROR" | "FAILURE")) => Bucket::Failed,
        (_, _, Some("PENDING" | "EXPECTED")) => Bucket::Running,
        _ => Bucket::Ready,
    }
}
pub(crate) fn snapshot(entries: &[Value], login: &str) -> Value {
    Value::Object(entries.iter().map(|pr| snapshot_row(pr, login)).collect())
}
fn snapshot_row(pr: &Value, login: &str) -> (String, Value) {
    let conflict = match field(pr, "mergeable") {
        "UNKNOWN" => None,
        "CONFLICTING" => Some(true),
        _ => Some(false),
    };
    let row = json!({
        "title":pr["title"], "draft":pr["isDraft"],"author":author(pr),
        "ci":ci(pr), "conflict":conflict,"sha":field(pr,"headRefOid"),
        "requested":requested(pr,login)
    });
    (field(pr, "url").to_owned(), row)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod parity;
#[cfg(test)]
mod watch_tests;
