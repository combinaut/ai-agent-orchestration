use super::{Agent, Alert, Roster, Snapshot, State};
use serde_json::{Value, json};

pub(super) fn restore(roster: &mut Roster, old: &State) {
    let live = roster
        .rows
        .iter()
        .map(|r| r.key().to_owned())
        .collect::<std::collections::BTreeSet<_>>();
    for row in &mut roster.rows {
        let prior = old.before["present"]
            .as_object()
            .and_then(|rows| rows.iter().find(|(_, v)| v["pane_id"] == row.pane));
        let Some((id, prior)) = prior else { continue };
        if row.session.is_empty() && !live.contains(id) {
            row.session = id.clone();
        }
        if row.key() == id && row.seq == "null" {
            row.seq = prior["state_change_seq"].to_string();
        }
    }
}
pub(super) fn status(r: &Agent, old: &State, next: &mut State, out: &mut Vec<Alert>, now: i64) {
    let pane = &r.pane;
    let key = format!("pane:{}", r.key());
    let stamp = format!("seen:{pane}");
    let since = *old.since.get(&stamp).unwrap_or(&now);
    next.since.insert(stamp, since);
    let (last, prev) = old
        .active
        .get(&key)
        .or_else(|| old.active.get(&format!("pane:{pane}")))
        .and_then(|v| v.split_once(' '))
        .unwrap_or(("", ""));
    let status = r.status.as_str();
    if matches!(prev, "blocked" | "error") && last != pane {
        out.push(Alert::start(&format!("WORKER {last} MOVED {pane}")));
    }
    if !matches!(
        status,
        "working" | "waiting" | "idle" | "done" | "blocked" | "error"
    ) {
        let age = if now - since < 120 { ",new" } else { "" };
        next.active
            .insert(format!("bad:{pane}"), format!("{pane}({status}{age})"));
        next.active.insert(key, format!("{pane} {prev}"));
        return;
    }
    if prev != status && matches!(prev, "blocked" | "error") {
        out.push(Alert::clear(&format!("WORKER {pane} RECOVERED {prev}")));
    }
    if prev != status && matches!(status, "blocked" | "error") {
        out.push(Alert::start(&format!("WORKER {pane} {status}")));
    }
    next.active.insert(key, format!("{pane} {status}"));
}
fn unreadable(state: &State) -> Vec<&str> {
    state
        .active
        .iter()
        .filter(|(k, _)| k.starts_with("bad:"))
        .map(|(_, v)| v.as_str())
        .collect()
}
pub(super) fn failures(old: &State, next: &State, out: &mut Vec<Alert>) {
    let bad = unreadable(next);
    if bad != unreadable(old) {
        out.push(if bad.is_empty() {
            Alert::clear("WORKER READFAIL cleared")
        } else {
            Alert::start(&format!("WORKER READFAIL {}", bad.join(" ")))
        });
    }
}
pub(super) fn capture(s: &Snapshot, state: &mut State) {
    let mut v = json!({"bad":{},"present":{},"unreadable":unreadable(state),"seen":{},"waiting":{},"review_waiting":{},"review_checked":{},"waiting_read_failures":[],"idle":{},"architect_idle":{}});
    for row in &s.roster.rows {
        capture_row(&mut v, row, state);
    }
    let keys = |prefix: &str| {
        state
            .active
            .keys()
            .filter_map(|k| k.strip_prefix(prefix))
            .collect::<Vec<_>>()
    };
    v["waiting_read_failures"] = json!(keys("read:"));
    v["signal_ids"] = json!(keys("signal:"));
    v["idle_done_ids"] = json!(keys("idle_done:"));
    v["resumed_done_ids"] = json!(keys("resumed:"));
    state.before = v;
}
fn capture_row(v: &mut Value, r: &Agent, s: &State) {
    let id = r.key();
    let pane = &r.pane;
    let status = s
        .active
        .get(&format!("pane:{id}"))
        .and_then(|v| v.split_once(' '))
        .map(|(_, status)| status);
    let seq = serde_json::from_str::<Value>(&r.seq).unwrap_or_default();
    let row = json!({"pane_id":pane,"workspace_id":r.workspace,"agent_session":{"value":r.session},"state_change_seq":seq,"agent_status":status,"name":r.name,"agent":r.provider,"tokens":{"role":r.role}});
    v["present"][id] = row.clone();
    v["seen"][pane] = json!(s.since.get(&format!("seen:{pane}")));
    if matches!(status, Some("error" | "blocked")) {
        v["bad"][id] = json!({"pane":pane,"state":status});
    }
    let owner = r.owner.as_deref().unwrap_or_default();
    let idle = format!("idle:{id}:{owner}");
    if let Some(t) = s.since.get(&idle) {
        v["idle"][pane] = json!({"since":t,"owner":owner,"session":r.session});
        if s.active.contains_key(&idle) {
            v["idle"][pane]["state"] = "fired".into();
        }
    }
    if let Some(t) = s.since.get(&format!("checked:{idle}")) {
        v["review_checked"][id] = json!(t);
    }
    if s.active.contains_key(&format!("review:{id}")) {
        v["review_waiting"][id] = json!({"pane":pane,"owner":owner,"seq":seq});
    }
    capture_wait(v, r, s, &row, &seq);
}
fn capture_wait(v: &mut Value, r: &Agent, s: &State, row: &Value, seq: &Value) {
    let owner = r.owner.as_deref().unwrap_or_default();
    let id = r.key();
    let pane = &r.pane;
    let wait = format!("wait:{id}:{owner}:{}", r.seq);
    if let Some(t) = s.since.get(&wait) {
        let stage = s
            .active
            .get(&wait)
            .map_or(0, |line| 1 + super::idle::stage(line));
        if r.role == "architect" {
            v["architect_idle"][pane] =
                json!({"since":t,"session":r.session,"seq":seq,"fired":stage>0});
        } else {
            v["waiting"][id] = json!({"row":row,"since":t,"stage":stage,"owner":owner,"sent":s.since.get(&format!("sent:{wait}"))});
        }
    }
}
