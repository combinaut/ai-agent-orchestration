use super::{Error, Result, Value};
use crate::{
    domain::{agents::Herdr, settings::Values},
    external::agents::Client,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default, Debug)]
pub(crate) struct Agent {
    pub pane: String,
    pub cwd: String,
    pub workspace: String,
    pub owner: Option<String>,
    pub session: String,
    pub status: String,
    pub role: String,
    pub name: String,
    pub provider: String,
    pub seq: String,
}
impl Agent {
    pub(crate) fn leader(&self) -> bool {
        matches!(self.role.as_str(), "architect" | "coordinator")
    }
    pub(crate) fn key(&self) -> &str {
        if self.session.is_empty() {
            &self.pane
        } else {
            &self.session
        }
    }
    fn parse(
        row: &Value,
        owners: &BTreeMap<String, String>,
        format: &crate::domain::agents::name_format::NameFormat,
    ) -> Result<Self> {
        let workspace = field(row, "workspace_id");
        let pane = field(row, "pane_id");
        if pane.is_empty() || pane.contains('/') {
            return Err(Error::Invalid("invalid agent pane".into()));
        }
        let mut name = field(row, "name");
        let mut role = field(&row["tokens"], "role");
        if crate::domain::agents::architect::live_architect(row, format) {
            role = "architect".into();
        }
        if name.is_empty() && role == "architect" {
            name = field(row, "terminal_title_stripped");
        }
        Ok(Self {
            cwd: field(row, "cwd"),
            pane,
            owner: owners.get(&workspace).cloned(),
            workspace,
            session: field(&row["agent_session"], "value"),
            status: field(row, "agent_status"),
            role,
            name,
            provider: field(row, "agent"),
            seq: row["state_change_seq"].to_string(),
        })
    }
}
pub(crate) fn field(row: &Value, key: &str) -> String {
    row[key].as_str().unwrap_or_default().to_owned()
}
pub(crate) struct Roster {
    pub rows: Vec<Agent>,
    pub owners_known: bool,
}
fn owners(client: &Client) -> Option<BTreeMap<String, String>> {
    let data = client.query(&["workspace", "list"]).ok()?;
    let rows = data["workspaces"].as_array()?;
    let mut owners = BTreeMap::new();
    for row in rows {
        let id = row["workspace_id"].as_str()?;
        if let Some(owner) = row["tokens"]["owner"].as_str().filter(|s| !s.is_empty()) {
            owners.insert(id.into(), owner.into());
        }
    }
    Some(owners)
}
pub(crate) fn collect(cfg: &Values) -> Result<Roster> {
    let client = Client::new(cfg, Some(Instant::now() + Duration::from_secs(12)));
    let mut data = client
        .query(&["agent", "list"])
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let rows = data["agents"]
        .as_array_mut()
        .filter(|r| r.len() <= 1024)
        .ok_or_else(|| Error::Invalid("invalid agent list".into()))?;
    crate::external::agents::questions::overlay(rows);
    let map = owners(&client);
    let owners_known = map.is_some();
    let map = map.unwrap_or_default();
    let format = client.name_format();
    Ok(Roster {
        rows: rows
            .iter()
            .map(|r| Agent::parse(r, &map, &format))
            .collect::<Result<_>>()?,
        owners_known,
    })
}
