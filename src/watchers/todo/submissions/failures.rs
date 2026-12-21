use super::{Alert, State};
use serde_json::json;
pub(super) fn record(
    name: &str,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
    now: i64,
    gap: i64,
) {
    let key = format!("failure:{name}");
    if next.since.contains_key(&key) {
        return;
    }
    let at = old.since.get(&key).copied();
    let due = at.is_none_or(|at| now - at >= gap.max(60));
    let reason = format!("no live architect named {name}");
    let count = old.before["todo_answer_fail"][name]["n"]
        .as_u64()
        .unwrap_or(0)
        .saturating_add(u64::from(due && at.is_some()));
    if due {
        let suffix = if count == 0 {
            String::new()
        } else {
            format!(" (repeat {count})")
        };
        alerts.push(Alert::start(&format!(
            "TODO READFAIL answer:{name}: {reason}{suffix}"
        )));
    }
    let sent = if due { now } else { at.unwrap_or(now) };
    next.since.insert(key, sent);
    next.before["todo_answer_fail"][name] = json!({"n":count,"reason":reason,"sent_at":sent});
}
pub(super) fn recovered(old: &State, next: &State, alerts: &mut Vec<Alert>) {
    for key in old
        .since
        .keys()
        .filter(|k| k.starts_with("failure:") && !next.since.contains_key(*k))
    {
        let name = &key[8..];
        alerts.push(Alert::clear(&format!(
            "TODO READ RECOVERED answer:{name}: no live architect named {name}"
        )));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn once_per_owner_and_repeat() {
        let mut s = State::default();
        let mut alerts = vec![];
        for now in [0, 30, 60] {
            let prior = std::mem::take(&mut s);
            record("Kit", &prior, &mut s, &mut alerts, now, 60);
            record("Kit", &prior, &mut s, &mut alerts, now, 60);
        }
        recovered(&s, &State::default(), &mut alerts);
        assert_eq!(alerts.len(), 3);
        assert!(alerts[1].text.ends_with("(repeat 1)"));
        assert_eq!(alerts[2].reason, "clear");
    }
}
