use super::{Herdr, Path};
use crate::{
    domain::slots::ProcessId,
    external::{machine::started_ms, publish},
};
use serde_json::Value;

pub(super) fn mapped(client: &impl Herdr, pane: &str, kind: &str, home: &Path) -> Option<String> {
    if kind != "claude" {
        return None;
    }
    let root = home.join(".claude");
    let row = publish::read(&root.join("context-usage/panes").join(pane)).ok()?;
    let id = row.trim();
    uuid::Uuid::parse_str(id).ok()?;
    let data = client
        .query(&["pane", "process-info", "--pane", pane])
        .ok()?;
    let info = &data["process_info"];
    if info["pane_id"] != pane {
        return None;
    }
    let mut sessions = info["foreground_processes"]
        .as_array()?
        .iter()
        .filter_map(|process| claude(&root, process));
    let current = sessions.next()?;
    (current == id && sessions.next().is_none()).then_some(current)
}

fn claude(root: &Path, process: &Value) -> Option<String> {
    let pid = process["pid"].as_u64()?;
    let text = publish::read(&root.join(format!("sessions/{pid}.json"))).ok()?;
    let session: Value = serde_json::from_str(&text).ok()?;
    let started = started_ms(ProcessId::new(u32::try_from(pid).ok()?)?)?;
    if session["pid"] != pid || session["startedAt"].as_u64()? < started {
        return None;
    }
    session["sessionId"].as_str().map(str::to_owned)
}
