use super::{Result, State, Store, Value, atomic, json};
pub(super) fn before(name: &str, s: &State) -> Value {
    if !s.before.is_null() && !matches!(name, "host" | "balance" | "context" | "todo") {
        return s.before.clone();
    }
    match name {
        "answers" => answers(s),
        "todo" => todo(s),
        "host" | "balance" => pressure(s, name),
        "pulls" => json!({"prs":{},"unreadable":[]}),
        _ => json!(s.active),
    }
}
fn answers(s: &State) -> Value {
    let unreadable = s
        .active
        .keys()
        .filter_map(|k| k.strip_prefix("failure:"))
        .collect::<Vec<_>>();
    let committed = s
        .active
        .iter()
        .filter(|(_, v)| v.starts_with("ANSWER "))
        .filter_map(|(k, _)| k.split('.').nth(1))
        .collect::<Vec<_>>();
    json!({"unreadable":unreadable,"committed":committed})
}
fn pressure(s: &State, name: &str) -> Value {
    let mut data = json!({"flags":{},"pending_recovery":s.since.contains_key("pending")});
    for (k, v) in &s.active {
        let (ratio, step) = v.split_once(':').unwrap_or(("0", "0"));
        data["flags"][k] = match k.as_str() {
            "load5" | "files" | "swap" => format!("{step}/{ratio}").into(),
            "slots" => step.parse::<i64>().unwrap_or_default().into(),
            _ => ratio.parse::<i64>().unwrap_or_default().into(),
        };
    }
    let missing = s
        .since
        .iter()
        .filter(|(k, _)| !k.starts_with("cpu:") && *k != "pending")
        .collect::<std::collections::BTreeMap<_, _>>();
    let grace = if name == "balance" { 3 } else { 1 };
    data["unreadable"] = json!(
        missing
            .iter()
            .filter(|(_, n)| ***n >= grace)
            .map(|(k, _)| *k)
            .collect::<Vec<_>>()
    );
    if name == "balance" {
        data["unreadable_passes"] = json!(missing);
        data["last_good"] = s.before["last_good"].clone();
        let ticks = s
            .since
            .iter()
            .filter_map(|(k, v)| Some((k.strip_prefix("cpu:")?, v)))
            .collect::<std::collections::BTreeMap<_, _>>();
        data["cpu_sample"] = json!({"ticks":ticks,"uptime":s.since.get("cpu:uptime").map(|t|std::time::Duration::from_millis(t.unsigned_abs()).as_secs_f64())});
    }
    data
}
fn todo(s: &State) -> Value {
    let mut data = json!({"scanned":s.since.contains_key("scanned"),"now":{}});
    let mut sources = std::collections::BTreeSet::new();
    for id in s.active.keys() {
        if let Some((source, text)) = id.split_once('\0') {
            sources.insert(source);
            data["now"][id] = json!({"source":source,"id":id,"text":text});
        }
    }
    let retry = s
        .since
        .iter()
        .filter_map(|(k, t)| Some((k.strip_prefix("answer:")?.split_once(':')?.0, t)))
        .collect::<std::collections::BTreeMap<_, _>>();
    if !retry.is_empty() {
        data["todo_answer_ids"] = json!(retry.keys().collect::<Vec<_>>());
        data["todo_answer_retry_at"] = json!(retry);
    }
    if !s.before["todo_answer_fail"].is_null() {
        data["todo_answer_fail"] = s.before["todo_answer_fail"].clone();
    }
    sources.extend(s.since.keys().filter_map(|k| k.strip_prefix("read:")));
    data["read"] = json!(sources);
    data["unreadable"] = json!(
        s.since
            .keys()
            .filter_map(|k| k.strip_prefix("failed:"))
            .collect::<Vec<_>>()
    );
    data
}

impl Store {
    pub(super) fn publish(&self, name: &str, state: &State, fails: i64) -> Result<()> {
        let mut query = self
            .conn
            .prepare("SELECT seq,at,line FROM history WHERE mode=? ORDER BY seq")?;
        let events = query
            .query_map([name], |r| {
                let (seq, at, line): (i64, i64, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
                Ok(json!({"seq":seq,"at":at,"line":line}))
            })?
            .collect::<rusqlite::Result<Vec<Value>>>()?;
        let lines: String = events
            .iter()
            .filter_map(|e| e["line"].as_str())
            .flat_map(|s| [s, "\n"])
            .collect();
        let mut data = json!({"before":before(name,state),"fails":fails,"events":events});
        if name == "context" {
            data["recycle:readings"] = state.before.clone();
        }
        if name == "hog" && state.since.contains_key("log_failed") {
            data["log_failed"] = true.into();
        }
        atomic(
            &self.dir.join(format!("{name}.json")),
            &serde_json::to_vec(&data)?,
        )?;
        atomic(&self.dir.join(format!("{name}.alerts")), lines.as_bytes())?;
        atomic(&self.dir.join(format!("{name}.heartbeat")), b"")
    }
}
