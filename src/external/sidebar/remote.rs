use super::{PathBuf, Session, Snapshot, env, io, json, order_path, pending_sidebar, publish};
use crate::{
    domain::agents::{Groups, Space},
    external::paths::Paths,
};
use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Deserialize)]
struct RemoteSnapshot {
    workspaces: Vec<Space>,
    panes: Vec<Value>,
    agents: Vec<AgentRowRaw>,
    #[serde(default)]
    tabs: Vec<Value>,
}

struct AgentRowRaw(Value);

impl<'de> Deserialize<'de> for AgentRowRaw {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let map = Map::<String, Value>::deserialize(deserializer)?;
        let valid_pane = map
            .get("pane_id")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.trim().is_empty());
        if !valid_pane {
            return Err(serde::de::Error::custom("agent row missing pane_id"));
        }
        Ok(Self(Value::Object(map)))
    }
}

impl From<RemoteSnapshot> for Snapshot {
    fn from(parsed: RemoteSnapshot) -> Self {
        Self {
            workspaces: parsed.workspaces,
            panes: parsed.panes,
            agents: parsed.agents.into_iter().map(|row| row.0).collect(),
            tabs: parsed.tabs,
        }
    }
}

pub(crate) fn socket_path(paths: &Paths, values: &crate::domain::settings::Values) -> PathBuf {
    if let Some(path) = env::var_os("HERDR_SOCKET_PATH").filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    if let Some(socket) = values.get("ORCH_HERDR_SOCKET").filter(|v| !v.is_empty()) {
        return PathBuf::from(socket);
    }
    let config = env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| paths.claude.home().join(".config"), PathBuf::from);
    config.join("herdr/herdr.sock")
}

impl Session {
    /// Opens a read-only sidebar handle without creating any directory on disk.
    pub(crate) fn read_only(paths: &Paths, socket: PathBuf) -> Self {
        let root = paths.orch.state("sidebar");
        let path = order_path(&root, &socket);
        Self {
            pending: pending_sidebar(paths.orch.root()),
            socket,
            path,
            home: paths.claude.home().into(),
        }
    }

    /// Loads live Herdr state and sidebar order, falling back to default order on corrupt JSON.
    pub(crate) fn load_read_only(&self) -> io::Result<(Snapshot, Groups, bool)> {
        let mut result = self.call("session.snapshot", &json!({}))?;
        let parsed: RemoteSnapshot = serde_json::from_value(result["snapshot"].take())?;
        let snapshot: Snapshot = parsed.into();
        let (saved, degraded) = self.read_saved_groups();
        let groups = Groups::resolve(&snapshot, saved);
        Ok((snapshot, groups, degraded))
    }

    /// Queries `agent.list` over the same Herdr Unix socket without spawning a subprocess.
    pub(crate) fn agent_list(&self) -> io::Result<Vec<Value>> {
        let mut result = self.call("agent.list", &json!({}))?;
        let rows: Vec<AgentRowRaw> = serde_json::from_value(result["agents"].take())?;
        Ok(rows.into_iter().map(|row| row.0).collect())
    }

    pub(crate) fn process_info(&self, pane: &str, end: std::time::Instant) -> io::Result<Value> {
        let mut result = self.call_until("pane.process_info", &json!({"pane_id":pane}), end)?;
        Ok(result["process_info"].take())
    }

    fn read_saved_groups(&self) -> (Groups, bool) {
        match publish::read(&self.path) {
            Ok(text) => serde_json::from_str(&text)
                .map_or_else(|_| (Groups::default(), true), |g| (g, false)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (Groups::default(), false),
            Err(_) => (Groups::default(), true),
        }
    }
}
