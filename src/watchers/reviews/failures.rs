use super::{
    Alert, BTreeMap, Mode, Poll, Result, Snapshot, State, Value, conditions, departures, for_page,
};
use serde_json::json;
type Errors = BTreeMap<String, String>;
pub(super) fn search(poll: &mut Poll, s: &mut Snapshot) -> Result<()> {
    for (index, query) in s.scope.queries.iter().enumerate() {
        match poll.search(query) {
            Ok(rows) => for_page(&mut s.rows, rows)?,
            Err(e) if s.mode == Mode::Pulls => {
                s.local
                    .insert(format!("failed:github:{index}"), e.to_string());
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
pub(super) fn facts(
    s: &Snapshot,
    row: &Value,
    failed: &mut Errors,
) -> Result<Option<Vec<(String, String)>>> {
    if s.mode == Mode::Pulls && row.get("gates").is_some_and(Value::is_null) {
        failed.insert(
            format!("failed:settings:{}", departures::key(row)),
            "settings unavailable".into(),
        );
    }
    match conditions::facts(row, s.mode, &s.bot) {
        Ok(f) => Ok(Some(f)),
        Err(e) if s.mode == Mode::Pulls => {
            failed.insert(format!("failed:pr:{}", departures::key(row)), e.to_string());
            Ok(None)
        }
        Err(e) => Err(e),
    }
}
fn busy(error: &str) -> bool {
    let text = error.to_lowercase();
    [
        "contention",
        "busy",
        "cooldown",
        "rate limit",
        "deferred",
        "lock timeout",
    ]
    .iter()
    .any(|p| text.contains(p))
}
pub(super) fn report(failed: &Errors, state: &mut State, old: &State, alerts: &mut Vec<Alert>) {
    let prior = old
        .before
        .get("reported_unreadable")
        .unwrap_or(&old.before["unreadable"]);
    let mut reported = vec![];
    let mut counts = json!({});
    let mut unreadable = vec![];
    for (key, error) in failed {
        let Some(source) = key.strip_prefix("failed:") else {
            continue;
        };
        unreadable.push(source);
        if !busy(error) || ready(source, old, prior, &mut counts) {
            reported.push(source);
        }
    }
    if !old.since.contains_key("baseline") {
        reported.retain(|source| *source == "owners");
        unreadable.retain(|source| *source == "owners");
    }
    if json!(reported) != *prior
        && (!reported.is_empty() || prior.as_array().is_some_and(|a| !a.is_empty()))
    {
        alerts.push(if reported.is_empty() {
            Alert::clear("PULLS READFAIL cleared")
        } else {
            Alert::start(&format!("PULLS READFAIL {}", reported.join(" ")))
        });
    }
    state.before["unreadable"] = json!(unreadable);
    state.before["reported_unreadable"] = json!(reported);
    state.before["deferred_passes"] = counts;
}

fn ready(source: &str, old: &State, prior: &Value, counts: &mut Value) -> bool {
    let n = old.before["deferred_passes"][source]
        .as_u64()
        .unwrap_or_default()
        .saturating_add(1);
    counts[source] = n.into();
    n >= 3
        || prior
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == source))
}
