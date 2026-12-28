use super::{Alert, State, Value};
use crate::external::watch::roster::field;
use serde_json::json;
pub(super) fn observe(
    next: &mut State,
    events: &mut Vec<Alert>,
    pr: &Value,
    facts: Vec<(String, String)>,
) {
    let url = field(pr, "url");
    let old = &next.before[&url];
    let ci = &pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"];
    let mut current = json!({"id":pr["id"],"title":pr["title"],"sha":pr["headRefOid"],"state":pr["state"],"decision":pr["reviewDecision"],"ci":ci});
    let mut threads = vec![];
    let mut requests = vec![];
    for (kind, line) in facts {
        let changed = if let Some(id) = kind.strip_prefix("thread:") {
            threads.push(id.to_owned());
            !contains(&old["threads"], id)
        } else if let Some(ids) = kind.strip_prefix("changes:") {
            requests = ids
                .split(',')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            requests.iter().any(|id| !contains(&old["requests"], id))
                || (pr["reviewDecision"] == "CHANGES_REQUESTED"
                    && old["decision"] != pr["reviewDecision"])
        } else if kind.starts_with("red:") {
            !matches!(old["ci"].as_str(), Some("FAILURE" | "ERROR"))
                || old["sha"] != pr["headRefOid"]
        } else {
            old["state"] != pr["state"]
        };
        if changed {
            events.push(Alert::start(&line));
        }
    }
    requests.sort();
    threads.sort();
    current["requests"] = json!(requests);
    current["threads"] = json!(threads);
    next.before[url] = current;
}
fn contains(rows: &Value, id: &str) -> bool {
    rows.as_array().is_some_and(|r| r.iter().any(|s| s == id))
}
