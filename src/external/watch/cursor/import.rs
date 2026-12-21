use super::{Alert, Result, Transaction, Value, params, queue};
pub(super) fn import(
    tx: &Transaction<'_>,
    name: &str,
    raw: &Value,
    seen: i64,
    now: i64,
) -> Result<i64> {
    let mut seq = seen;
    for event in raw["events"].as_array().into_iter().flatten() {
        let Some(n) = event["seq"].as_i64().filter(|n| *n > 0) else {
            continue;
        };
        let row: Value = serde_json::from_str(event["line"].as_str().unwrap_or("{}"))?;
        let at = event["at"]
            .as_f64()
            .and_then(|n| std::time::Duration::try_from_secs_f64(n).ok())
            .and_then(|v| i64::try_from(v.as_secs()).ok())
            .unwrap_or(now)
            .min(now);
        let prior = seq;
        seq = seq.max(n);
        if at <= now - 3600 {
            continue;
        }
        tx.execute(
            "INSERT OR IGNORE INTO history VALUES(?,?,?,?)",
            params![name, n, at, row.to_string()],
        )?;
        if n <= prior {
            continue;
        }
        let alerts = row["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|s| parse(name, s))
            .collect::<Vec<_>>();
        queue::enqueue(tx, name, &alerts, at)?;
    }
    Ok(seq)
}
pub(super) fn parse(name: &str, s: &str) -> Alert {
    if s.ends_with(" cleared") || s.starts_with("CLEARED ") || s.contains(" RECOVERED") {
        return Alert::clear(s);
    }
    let mut a = Alert::start(s);
    let owner_index = match name {
        "context" if s.starts_with("RECYCLE-WORKER") => 2,
        "workers"
            if ["WORKER IDLE ", "WORKER QUESTION ", "WORKER DONE "]
                .iter()
                .any(|p| s.starts_with(p)) =>
        {
            3
        }
        "pulls" => 2,
        "todo" if s.starts_with("TODO ANSWER ") => 2,
        _ => return a,
    };
    a.owner = s
        .split_whitespace()
        .nth(owner_index)
        .and_then(|word| word.strip_prefix("owner="))
        .filter(|id| {
            !id.is_empty()
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
        .map(str::to_owned);
    a
}
