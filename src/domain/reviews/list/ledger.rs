use super::field;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
pub(crate) enum Change {
    Claim(bool),
    Mark,
    Release,
}
pub(crate) fn heads(entry: &Value) -> Map<String, Value> {
    if let Some(map) = entry["heads"].as_object() {
        return map
            .iter()
            .filter(|(_, v)| v.is_object())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
    }
    let sha = field(entry, "sha");
    if !entry["heads"].is_null() || sha.is_empty() {
        return Map::new();
    }
    Map::from_iter([(
        sha.into(),
        json!({"state":"done","agent":entry["agent"],"pane":entry["pane"],"at":entry["at"]}),
    )])
}
pub(crate) fn change(
    data: &mut Value,
    url: &str,
    sha: &str,
    mut mark: Value,
    action: &Change,
) -> bool {
    let mut known = heads(&data[url]);
    let old = known.get(sha).unwrap_or(&Value::Null);
    let state = field(old, "state");
    match action {
        Change::Claim(retake) => {
            if !old.is_null() && state != "retry" && !(*retake && state == "done") {
                return false;
            }
            mark["state"] = json!("pending");
            if !old.is_null() {
                mark["previous"] = old.get("previous").unwrap_or(old).clone();
            }
        }
        Change::Mark if mark["state"] != "done" && !old["previous"].is_null() => {
            mark["previous"] = old["previous"].clone();
        }
        Change::Release if !matches!(state, "pending" | "blocked") => return true,
        Change::Release => mark = old["previous"].clone(),
        Change::Mark => (),
    }
    if mark.is_null() {
        known.remove(sha);
    } else {
        known.insert(sha.into(), mark);
    }
    prune(&mut known);
    if known.is_empty() {
        if let Some(map) = data.as_object_mut() {
            map.remove(url);
        }
    } else {
        data[url] = json!({"heads":known});
    }
    true
}
fn prune(known: &mut Map<String, Value>) {
    let mut done = known
        .iter()
        .filter(|(_, r)| r["state"] == "done")
        .map(|(key, r)| (field(r, "at"), key.clone()))
        .collect::<Vec<_>>();
    done.sort_unstable();
    let n = done.len().saturating_sub(20);
    let remove = done.into_iter().take(n).map(|(_, k)| k).collect::<Vec<_>>();
    for k in remove {
        known.remove(&k);
    }
}
pub(crate) fn submitted<'a>(rows: impl Iterator<Item = &'a Value>, login: &str) -> Vec<&'a Value> {
    rows.filter(|r| r["user"]["login"] == login && !field(r, "submitted_at").is_empty())
        .collect()
}
pub(crate) fn ids(list: &[&Value]) -> String {
    list.iter()
        .map(|r| r["id"].to_string())
        .collect::<Vec<_>>()
        .join(",")
}
pub(crate) fn latest<'a>(list: &[&'a Value], head: &str, seen: &str) -> Option<&'a Value> {
    let skip = seen.split(',').collect::<HashSet<_>>();
    list.iter()
        .copied()
        .filter(|r| r["commit_id"] == head && !skip.contains(r["id"].to_string().as_str()))
        .max_by_key(|r| field(r, "submitted_at"))
}
#[test]
fn retake_survives_retries() {
    let mut data = json!({});
    let done = json!({"state":"done","at":"first"});
    change(&mut data, "pr", "a", done.clone(), &Change::Mark);
    assert!(!change(
        &mut data,
        "pr",
        "a",
        json!({}),
        &Change::Claim(false)
    ));
    for _ in 0..3 {
        assert!(change(
            &mut data,
            "pr",
            "a",
            json!({}),
            &Change::Claim(true)
        ));
        change(
            &mut data,
            "pr",
            "a",
            json!({"state":"retry"}),
            &Change::Mark,
        );
    }
    change(&mut data, "pr", "a", json!({}), &Change::Claim(false));
    change(&mut data, "pr", "a", Value::Null, &Change::Release);
    assert_eq!(data["pr"]["heads"]["a"], done);
}
