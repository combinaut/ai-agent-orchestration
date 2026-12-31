use super::{PathBuf, Session, Snapshot, env, io, json, order_path, pending_sidebar, publish};
use crate::{domain::agents::Groups, external::paths::Paths};
use serde_json::Value;

pub(crate) fn socket_path(paths: &Paths) -> PathBuf {
    if let Some(path) = env::var_os("HERDR_SOCKET_PATH").filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    if let Ok(values) = crate::external::settings::values()
        && let Some(socket) = values.get("ORCH_HERDR_SOCKET").filter(|v| !v.is_empty())
    {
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
    pub(crate) fn load_read_only(&self, paths: &Paths) -> io::Result<(Snapshot, Groups, bool)> {
        let mut result = self.call("session.snapshot", &json!({}))?;
        let raw = result["snapshot"].take();
        if !raw["agents"].is_array() {
            return Err(io::Error::other("missing Herdr agents"));
        }
        let mut snapshot: Snapshot = serde_json::from_value(raw)?;
        crate::external::agents::questions::overlay_read_only(paths, &mut snapshot.agents);
        let (saved, degraded) = self.read_saved_groups();
        let groups = Groups::resolve(&snapshot, saved);
        Ok((snapshot, groups, degraded))
    }

    /// Queries `agent.list` over the same Herdr Unix socket without spawning a subprocess.
    pub(crate) fn agent_list(&self) -> io::Result<Vec<Value>> {
        let mut result = self.call("agent.list", &json!({}))?;
        let rows = result["agents"]
            .as_array_mut()
            .ok_or_else(|| io::Error::other("missing Herdr agents"))?;
        Ok(std::mem::take(rows))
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
