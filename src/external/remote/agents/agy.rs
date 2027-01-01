#[cfg(test)]
mod tests;

use super::{MAX_AGENTS, Session, missing_session, text};
use crate::external::remote::tailscale::process;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const PANES: usize = 4;
const REFRESH: Duration = Duration::from_secs(3);
const BUDGET: Duration = Duration::from_millis(600);

pub(in crate::external::remote) fn root(home: &Path) -> PathBuf {
    std::env::var_os("AGY_HOME").map_or_else(|| home.join(".gemini/antigravity-cli"), PathBuf::from)
}

#[derive(Default)]
pub(in crate::external::remote) struct Presence {
    recent: HashMap<String, Probe>,
}

struct Probe {
    pid: u32,
    checked: Instant,
    session: Option<String>,
}

impl Presence {
    pub(super) fn enrich(&mut self, agents: &mut [Value], home: &Path, session: &Session) {
        let now = Instant::now();
        let end = now + BUDGET;
        self.resolve(
            agents,
            &root(home),
            now,
            |pane| session.process_info(pane, end).ok(),
            |pid| files(pid, end),
        );
    }

    fn resolve(
        &mut self,
        agents: &mut [Value],
        root: &Path,
        now: Instant,
        mut info: impl FnMut(&str) -> Option<Value>,
        mut files: impl FnMut(u32) -> Option<Vec<u8>>,
    ) {
        let mut previous = std::mem::take(&mut self.recent);
        let candidates = agents
            .iter_mut()
            .take(MAX_AGENTS)
            .filter(|row| matches!(text(row, "agent"), "agy" | "gemini") && missing_session(row));
        for row in candidates.take(PANES) {
            let pane = text(row, "pane_id");
            let Some(pid) = info(pane).and_then(|v| foreground(&v, pane)) else {
                continue;
            };
            let probe = match previous.remove(pane) {
                Some(last) if last.pid == pid && now.duration_since(last.checked) < REFRESH => last,
                _ => Probe {
                    pid,
                    checked: now,
                    session: files(pid).and_then(|bytes| identify(&bytes, pid, root)),
                },
            };
            let name = pane.to_owned();
            if let Some(sid) = &probe.session {
                row["agent_session"] = json!({"value":sid});
            }
            self.recent.insert(name, probe);
        }
    }
}

fn foreground(info: &Value, pane: &str) -> Option<u32> {
    if pane.is_empty() || info["pane_id"] != pane {
        return None;
    }
    let mut processes = info["foreground_processes"]
        .as_array()?
        .iter()
        .filter(|p| p["name"] == "agy");
    let pid = u32::try_from(processes.next()?["pid"].as_u64()?).ok()?;
    (pid != 0 && processes.next().is_none()).then_some(pid)
}

fn files(pid: u32, end: Instant) -> Option<Vec<u8>> {
    let remaining = end.checked_duration_since(Instant::now())?;
    let mut cmd = Command::new(if cfg!(target_os = "macos") {
        "/usr/sbin/lsof"
    } else {
        "/usr/bin/lsof"
    });
    cmd.args(["-nP", "-a", "-p", &pid.to_string(), "-F0pcfn"]);
    process::capture(cmd, remaining.min(Duration::from_millis(250))).ok()
}

fn identify(bytes: &[u8], pid: u32, root: &Path) -> Option<String> {
    let prefix = format!("p{pid}\0cagy\0");
    let body = bytes.strip_prefix(prefix.as_bytes())?;
    let folder = root.join("presence");
    let mut found = None;
    for field in body.split(|b| *b == 0) {
        let Some(raw) = field.strip_prefix(b"n") else {
            continue;
        };
        let path = Path::new(std::str::from_utf8(raw).ok()?);
        if path.parent() != Some(folder.as_path())
            || path.extension().is_none_or(|ext| ext != "lock")
        {
            continue;
        }
        let id = path.file_stem()?.to_str()?;
        if found.is_some() || uuid::Uuid::try_parse(id).ok()?.to_string() != id {
            return None;
        }
        found = Some(id.to_owned());
    }
    found
}
