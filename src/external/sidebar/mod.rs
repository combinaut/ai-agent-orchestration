use super::{paths::Paths, publish};
use crate::domain::agents::{Groups, Snapshot};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
mod config;
mod font;
mod frame;
mod lifecycle;
mod rpc;
mod tabbar;
mod tags;
const SOURCE: &str = "plugin:combinaut.agents";
pub(crate) struct Session {
    pending: PathBuf,
    socket: PathBuf,
    home: PathBuf,
    path: PathBuf,
}
pub(crate) fn pending_sidebar(root: &Path) -> PathBuf {
    root.join("setup/journal/pending-sidebar")
}

pub(crate) fn clear_pending(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

pub(crate) fn order_path(root: &Path, socket: &Path) -> PathBuf {
    let hash = Sha256::digest(socket.as_os_str().as_encoded_bytes());
    let id = u64::from_be_bytes(hash[..8].try_into().unwrap_or_default());
    root.join(format!("agent-order-{id:016x}.json"))
}
fn view() -> Value {
    let sort = ["workspace_order", "role", "tab_order", "pane_order"].map(|name| {
        let field = if name == "role" {
            json!({"token":name})
        } else {
            Value::from(name)
        };
        json!({"field":field,"order":"asc"})
    });
    json!({"source":SOURCE,"label":"fixed","sort":sort})
}
fn icon_fallback(groups: &Groups, detect: impl FnOnce() -> &'static str) -> &'static str {
    match groups.options.get("icons").and_then(Value::as_str) {
        Some("Font" | "Text" | "Off") => "Text",
        _ => detect(),
    }
}

impl Session {
    pub(crate) fn open() -> io::Result<Self> {
        let paths = Paths::from_env().map_err(io::Error::other)?;
        let socket = PathBuf::from(
            env::var_os("HERDR_SOCKET_PATH")
                .ok_or_else(|| io::Error::other("HERDR_SOCKET_PATH is required"))?,
        );
        let root = paths.orch.state("sidebar");
        fs::create_dir_all(&root)?;
        let path = order_path(&root, &socket);
        Ok(Self {
            pending: pending_sidebar(paths.orch.root()),
            socket,
            path,
            home: paths.claude.home().into(),
        })
    }
    pub(crate) fn for_popup() -> io::Result<Option<Self>> {
        if env::var_os("HERDR_SOCKET_PATH").is_none_or(|v| v.is_empty()) {
            return Ok(None);
        }
        Self::open().map(Some)
    }
    pub(crate) fn default_icons(&self, groups: &Groups) -> &'static str {
        icon_fallback(groups, || font::Font::default().detect(0., &self.home))
    }
    pub(crate) fn load(&self) -> io::Result<(Snapshot, Groups)> {
        let mut result = self.call("session.snapshot", &json!({}))?;
        let mut snapshot: Snapshot = serde_json::from_value(result["snapshot"].take())?;
        super::agents::questions::overlay(&mut snapshot.agents);
        let saved = match publish::read(&self.path) {
            Ok(text) => serde_json::from_str(&text)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Groups::default(),
            Err(e) => return Err(e),
        };
        let groups = Groups::resolve(&snapshot, saved);
        Ok((snapshot, groups))
    }
    fn lock(&self, ext: &str, wait: Duration) -> io::Result<Option<fs::File>> {
        let lock = fs::File::options()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(self.path.with_extension(ext))?;
        let until = Instant::now() + wait;
        loop {
            match lock.try_lock() {
                Ok(()) => return Ok(Some(lock)),
                Err(fs::TryLockError::Error(e)) => return Err(e),
                Err(fs::TryLockError::WouldBlock) if Instant::now() >= until => return Ok(None),
                Err(fs::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }
    pub(crate) fn apply(&self, step: isize) -> io::Result<Option<Groups>> {
        let auto = step == 0;
        let Some(_lock) = self.lock(
            "lock",
            if auto {
                Duration::ZERO
            } else {
                Duration::from_secs(8)
            },
        )?
        else {
            return if auto {
                Ok(None)
            } else {
                Err(io::Error::other("Agent order lock timed out"))
            };
        };
        let (data, mut groups) = self.load()?;
        let id = env::var("HERDR_WORKSPACE_ID").unwrap_or_default();
        if !auto && !groups.shift(&id, step) {
            return Ok(None);
        }
        self.commit(&data, &mut groups)?;
        Ok(Some(groups))
    }
    pub(crate) fn edit(
        &self,
        edits: &crate::domain::agents::sidebar::Edits,
    ) -> io::Result<(Snapshot, Groups)> {
        let (data, groups) = self
            .edit_order(edits)
            .map_err(|e| io::Error::other(format!("{}: {e}", self.path.display())))?;
        self.write_config(&groups)?;
        Ok((data, groups))
    }
    fn edit_order(
        &self,
        edits: &crate::domain::agents::sidebar::Edits,
    ) -> io::Result<(Snapshot, Groups)> {
        let _lock = self
            .lock("lock", Duration::from_secs(8))?
            .ok_or_else(|| io::Error::other("Agent order lock timed out"))?;
        let (data, mut groups) = self.load()?;
        edits.merge(&mut groups);
        self.commit(&data, &mut groups)?;
        Ok((data, groups))
    }
    fn commit(&self, data: &Snapshot, groups: &mut Groups) -> io::Result<()> {
        self.call("agent.view.set", &view())?;
        self.restore_tags(data, groups)?;
        if let Err(e) = self.save(data, groups) {
            if !self.path.exists() {
                let _ = self.call("agent.view.clear", &json!({"source":SOURCE}));
            }
            return Err(e);
        }
        Ok(())
    }
    fn save(&self, data: &Snapshot, groups: &Groups) -> io::Result<()> {
        let desired = groups.spaces(data);
        if desired
            .iter()
            .copied()
            .ne(data.workspaces.iter().map(|w| w.workspace_id.as_str()))
        {
            self.call("workspace.move_block", &json!({"workspace_ids":desired}))?;
        }
        let text = format!("{}\n", serde_json::to_string(groups)?);
        if publish::optional(&self.path)? != text {
            publish::write(&self.path, &text)?;
        }
        Ok(())
    }
}
