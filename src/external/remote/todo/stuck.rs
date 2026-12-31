use crate::domain::{
    agents::text,
    remote::todo::{StuckInput, StuckReason},
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
};

const MAX_WORKERS_BYTES: u64 = 8 * 1024 * 1024;

pub(super) fn collect(
    workers_path: &Path,
    live_agents: Option<&[Value]>,
    now_utc: u64,
) -> Vec<StuckInput> {
    let live_status = live_pane_statuses(live_agents);
    let mut out = Vec::new();
    let mut seen_panes = HashSet::new();
    if let Some(data) = read_json(workers_path, MAX_WORKERS_BYTES) {
        let before = &data["before"];
        push_waiting(before, &live_status, now_utc, &mut seen_panes, &mut out);
        push_bad(before, &live_status, &mut seen_panes, &mut out);
        push_arch_idle(before, &live_status, now_utc, &mut seen_panes, &mut out);
        push_unreadable(before, &live_status, &mut seen_panes, &mut out);
    }
    if let Some(agents) = live_agents {
        push_live_stuck(agents, &mut seen_panes, &mut out);
    }
    out
}

fn live_pane_statuses(live_agents: Option<&[Value]>) -> HashMap<&str, &str> {
    let Some(agents) = live_agents else {
        return HashMap::new();
    };
    agents
        .iter()
        .filter_map(|a| {
            let pane = text(a, "pane_id");
            (!pane.is_empty()).then_some((pane, text(a, "agent_status")))
        })
        .collect()
}

fn read_json(path: &Path, limit: u64) -> Option<Value> {
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > limit {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn pane_recovered(pane: &str, live: &HashMap<&str, &str>) -> bool {
    !pane.is_empty()
        && !live.is_empty()
        && matches!(live.get(pane).copied(), None | Some("working"))
}

fn push_waiting(
    before: &Value,
    live: &HashMap<&str, &str>,
    now_utc: u64,
    seen: &mut HashSet<String>,
    out: &mut Vec<StuckInput>,
) {
    for (id, entry) in before["waiting"].as_object().into_iter().flatten() {
        if entry["stage"].as_u64().unwrap_or(0) == 0 {
            continue;
        }
        let pane = text(&entry["row"], "pane_id");
        if pane_recovered(pane, live) || (!pane.is_empty() && !seen.insert(pane.to_owned())) {
            continue;
        }
        let mins = entry["since"]
            .as_u64()
            .map(|since| now_utc.saturating_sub(since) / 60);
        out.push(StuckInput {
            key: format!("wait:{id}"),
            name: text(&entry["row"], "name").to_owned(),
            owner: text(entry, "owner").to_owned(),
            reason: StuckReason::Waiting,
            minutes: mins,
        });
    }
}

fn push_bad(
    before: &Value,
    live: &HashMap<&str, &str>,
    seen: &mut HashSet<String>,
    out: &mut Vec<StuckInput>,
) {
    for (id, entry) in before["bad"].as_object().into_iter().flatten() {
        let pane = text(entry, "pane");
        if pane_recovered(pane, live) || (!pane.is_empty() && !seen.insert(pane.to_owned())) {
            continue;
        }
        let reason = if text(entry, "state") == "error" {
            StuckReason::Error
        } else {
            StuckReason::Blocked
        };
        let row = &before["present"][id];
        out.push(StuckInput {
            key: format!("bad:{id}"),
            name: text(row, "name").to_owned(),
            owner: String::new(),
            reason,
            minutes: None,
        });
    }
}

fn push_arch_idle(
    before: &Value,
    live: &HashMap<&str, &str>,
    now_utc: u64,
    seen: &mut HashSet<String>,
    out: &mut Vec<StuckInput>,
) {
    for (pane, entry) in before["architect_idle"].as_object().into_iter().flatten() {
        if entry["fired"] != true || pane_recovered(pane, live) || !seen.insert(pane.clone()) {
            continue;
        }
        let mins = entry["since"]
            .as_u64()
            .map(|since| now_utc.saturating_sub(since) / 60);
        let name = find_present_name(before, pane);
        out.push(StuckInput {
            key: format!("arch:{pane}"),
            name: name.clone(),
            owner: name,
            reason: StuckReason::ArchitectIdle,
            minutes: mins,
        });
    }
}

fn find_present_name(before: &Value, pane: &str) -> String {
    before["present"]
        .as_object()
        .into_iter()
        .flatten()
        .find_map(|(_, row)| (text(row, "pane_id") == pane).then(|| text(row, "name").to_owned()))
        .unwrap_or_default()
}

fn push_unreadable(
    before: &Value,
    live: &HashMap<&str, &str>,
    seen: &mut HashSet<String>,
    out: &mut Vec<StuckInput>,
) {
    for raw in before["unreadable"].as_array().into_iter().flatten() {
        let Some(entry) = raw.as_str() else { continue };
        let pane = entry.split('(').next().unwrap_or(entry).trim();
        if pane.is_empty() || pane_recovered(pane, live) || !seen.insert(pane.to_owned()) {
            continue;
        }
        let name = find_present_name(before, pane);
        out.push(StuckInput {
            key: format!("unreadable:{pane}"),
            name,
            owner: String::new(),
            reason: StuckReason::Unreadable,
            minutes: None,
        });
    }
}

fn push_live_stuck(agents: &[Value], seen: &mut HashSet<String>, out: &mut Vec<StuckInput>) {
    for agent in agents {
        let reason = match text(agent, "agent_status") {
            "error" => StuckReason::Error,
            "blocked" => StuckReason::Blocked,
            _ => continue,
        };
        let pane = text(agent, "pane_id");
        if !pane.is_empty() && !seen.insert(pane.to_owned()) {
            continue;
        }
        let name = text(agent, "name");
        out.push(StuckInput {
            key: format!("live:{pane}:{name}"),
            name: name.to_owned(),
            owner: text(agent, "workspace_label").to_owned(),
            reason,
            minutes: None,
        });
    }
}
