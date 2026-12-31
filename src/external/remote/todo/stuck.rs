use crate::{
    domain::remote::todo::{StuckInput, StuckReason},
    external::todo::read::read_bounded,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    io,
    path::Path,
};

#[derive(Deserialize)]
pub(super) struct AgentRow {
    pub pane_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(skip)]
    pub owner: String,
    #[serde(default)]
    workspace_id: String,
    #[serde(default)]
    pub agent_status: String,
}

#[derive(Deserialize)]
struct Waiting {
    row: AgentRow,
    stage: u64,
    since: u64,
    owner: String,
}

#[derive(Deserialize)]
struct Bad {
    pane: String,
    state: String,
}

#[derive(Deserialize)]
struct Idle {
    fired: bool,
    since: u64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Before {
    present: BTreeMap<String, AgentRow>,
    waiting: BTreeMap<String, Waiting>,
    bad: BTreeMap<String, Bad>,
    architect_idle: BTreeMap<String, Idle>,
    unreadable: Vec<String>,
}

#[derive(Deserialize)]
struct Workers {
    before: Before,
}

type Alerts = BTreeMap<String, StuckInput>;

pub(super) fn read(path: &Path, now: u64) -> io::Result<Alerts> {
    let Some(bytes) = read_bounded(path, 8 * 1024 * 1024)? else {
        return Ok(Alerts::new());
    };
    let Workers { before } = serde_json::from_slice(&bytes)?;
    build(before, now)
}

fn build(before: Before, now: u64) -> io::Result<Alerts> {
    let mut alerts = Alerts::new();
    let names: BTreeMap<_, _> = before
        .present
        .values()
        .map(|p| (p.pane_id.as_str(), p.name.as_str()))
        .collect();
    let mut add = |pane: &str, reason, since: Option<u64>| {
        let name = names.get(pane).copied().unwrap_or_default();
        let mut input = item(pane, name, "", reason);
        input.minutes = since.map(|ts| now.saturating_sub(ts) / 60);
        alerts.insert(pane.to_owned(), input);
    };
    for raw in before.unreadable {
        let pane = raw.split('(').next().unwrap_or_default().trim();
        add(pane, StuckReason::Unreadable, None);
    }
    for (pane, idle) in before.architect_idle {
        if idle.fired {
            add(&pane, StuckReason::ArchitectIdle, Some(idle.since));
        }
    }
    for bad in before.bad.values() {
        let reason = reason(&bad.state).ok_or_else(|| io::Error::other("invalid worker state"))?;
        add(&bad.pane, reason, None);
    }
    add_waiting(&mut alerts, &before.waiting, now);
    Ok(alerts)
}

fn add_waiting(alerts: &mut Alerts, waiting: &BTreeMap<String, Waiting>, now: u64) {
    for wait in waiting.values().filter(|w| w.stage > 0) {
        let p = &wait.row;
        let mut input = item(&p.pane_id, &p.name, &wait.owner, StuckReason::Waiting);
        input.minutes = Some(now.saturating_sub(wait.since) / 60);
        alerts.insert(p.pane_id.clone(), input);
    }
}

fn reason(status: &str) -> Option<StuckReason> {
    match status {
        "error" => Some(StuckReason::Error),
        "blocked" => Some(StuckReason::Blocked),
        _ => None,
    }
}

fn item(pane: &str, name: &str, owner: &str, reason: StuckReason) -> StuckInput {
    StuckInput {
        key: pane.into(),
        name: name.into(),
        owner: owner.into(),
        reason,
        minutes: None,
    }
}

pub(super) struct Panes {
    pub rows: Vec<AgentRow>,
    pub owners: crate::domain::remote::agents::Owners,
}

pub(super) fn collect(
    panes: Option<&Panes>,
    alerts: Option<&Alerts>,
    mut seen: HashSet<String>,
) -> Vec<StuckInput> {
    let Some(panes) = panes else {
        return alerts
            .into_iter()
            .flat_map(|m| m.values())
            .filter(|a| seen.insert(a.key.clone()))
            .cloned()
            .map(|mut alert| {
                alert.owner.clear();
                alert
            })
            .collect();
    };
    let mut out = Vec::new();
    for p in &panes.rows {
        if !seen.insert(p.pane_id.clone()) || p.agent_status == "working" {
            continue;
        }
        if let Some(input) = panes.alert(p, alerts.and_then(|m| m.get(&p.pane_id))) {
            out.push(input);
        }
    }
    out
}

impl Panes {
    fn alert(&self, p: &AgentRow, alert: Option<&StuckInput>) -> Option<StuckInput> {
        let reason = alert
            .map(|a| a.reason)
            .or_else(|| reason(&p.agent_status))?;
        let owner = self
            .owners
            .get(&p.owner)
            .or_else(|| self.owners.get(&alert?.owner))
            .or_else(|| self.owners.workspaces.get(&p.workspace_id));
        let mut input = item(
            &p.pane_id,
            &p.name,
            owner.map_or("", String::as_str),
            reason,
        );
        input.minutes = alert.and_then(|a| a.minutes);
        Some(input)
    }
}
