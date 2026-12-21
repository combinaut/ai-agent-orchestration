use super::{State, Value, json};
pub(super) fn restore(name: &str, data: &mut Value, s: &mut State) {
    let before = data["before"].take();
    if before.is_null() {
        return;
    }
    match name {
        "prs" | "pulls" => {
            reviews(name, before, s);
        }
        "audit" => s.before = before,
        "workers" => workers(s, before),
        "context" | "hog" => {
            s.active = serde_json::from_value(before).unwrap_or_default();
            if name == "context" {
                s.before = data["recycle:readings"].take();
            }
            if data["log_failed"] == true {
                s.since.insert("log_failed".into(), 1);
            }
        }
        "host" | "balance" => pressure(s, &before),
        "todo" => todo(s, &before),
        _ => {}
    }
}
fn pressure(s: &mut State, b: &Value) {
    for (name, flag) in b["flags"].as_object().into_iter().flatten() {
        let level = if let Some((step, ratio)) = flag.as_str().and_then(|v| v.split_once('/')) {
            format!("{ratio}:{step}")
        } else if name == "slots" {
            format!("0:{flag}")
        } else {
            format!("{flag}:0")
        };
        s.active.insert(name.clone(), level);
    }
    if b["pending_recovery"] == true {
        s.since.insert("pending".into(), 1);
    }
    for key in b["unreadable"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        s.since.insert(key.into(), 3);
    }
    s.before = json!({"last_good":b["last_good"]});
}
fn todo(s: &mut State, b: &Value) {
    if b["scanned"] == true {
        s.since.insert("scanned".into(), 1);
    }
    for (id, item) in b["now"].as_object().into_iter().flatten() {
        let (Some(name), Some(text)) = (item["source"].as_str(), item["text"].as_str()) else {
            continue;
        };
        s.active.insert(id.clone(), format!("{name}: {text}"));
        s.since.insert(id.clone(), 0);
    }
    for source in b["read"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        s.since.insert(format!("read:{source}"), 1);
    }
    s.before = json!({"todo_answer_fail":b["todo_answer_fail"]});
}
fn workers(s: &mut State, b: Value) {
    for (id, row) in b["present"].as_object().into_iter().flatten() {
        let (Some(pane), Some(status)) = (row["pane_id"].as_str(), row["agent_status"].as_str())
        else {
            continue;
        };
        s.active
            .insert(format!("pane:{id}"), format!("{pane} {status}"));
        if let Some(t) = seconds(&b["seen"][pane]) {
            s.since.insert(format!("seen:{pane}"), t);
        }
    }
    waiting(s, &b);
    for id in b["signal_ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        s.active.insert(format!("signal:{id}"), String::new());
    }
    s.before = b;
}
fn seconds(value: &Value) -> Option<i64> {
    i64::try_from(
        std::time::Duration::try_from_secs_f64(value.as_f64()?)
            .ok()?
            .as_secs(),
    )
    .ok()
}

fn reviews(name: &str, before: Value, s: &mut State) {
    let rows = if name == "pulls" {
        s.since.insert("baseline".into(), 1);
        &before["prs"]
    } else {
        &before
    };
    for row in rows
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::values)
    {
        if let Some(id) = row["id"]
            .as_str()
            .filter(|_| !matches!(row["state"].as_str(), Some("CLOSED" | "MERGED")))
        {
            s.active.insert(format!("id:{id}"), String::new());
        }
    }
    s.before = before;
}

fn waiting(s: &mut State, b: &Value) {
    for (id, entry) in b["waiting"].as_object().into_iter().flatten() {
        let (Some(owner), Some(t)) = (entry["owner"].as_str(), seconds(&entry["since"])) else {
            continue;
        };
        let row = &entry["row"];
        let key = format!("wait:{id}:{owner}:{}", row["state_change_seq"]);
        s.since.insert(key.clone(), t);
        let Some(sent) = seconds(&entry["sent"]) else {
            continue;
        };
        s.since.insert(format!("sent:{key}"), sent);
        let pane = row["pane_id"].as_str().unwrap_or_default();
        let name = row["name"].as_str().unwrap_or("worker");
        let stage = match entry["stage"].as_u64() {
            Some(3) => " ESCALATE",
            Some(2) => " REPEAT",
            _ => "",
        };
        s.active.insert(key,format!("WORKER WAITING {name} pane={pane} owner={owner} {}m session={id}{stage} (may be waiting on its own job)",(sent-t)/60));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prior_stages_and_readings() {
        let mut s = State::default();
        let mut data = json!({"before":{"waiting":{"sid":{"owner":"w","row":{"pane_id":"p","state_change_seq":1},"stage":2,"since":80.5,"sent":880.5}}}});
        restore("workers", &mut data, &mut s);
        assert!(s.active["wait:sid:w:1"].contains(" REPEAT "));
        assert_eq!(s.since["sent:wait:sid:w:1"], 880);
        let mut data =
            json!({"before":{"sid":"RECYCLE x"},"recycle:readings":{"sid":{"tokens":320_000}}});
        restore("context", &mut data, &mut s);
        assert_eq!(s.before["sid"]["tokens"], 320_000);
    }
}
