use super::{Paths, Pid, Value, state, test_kill_process, text, valid_pane};
use crate::external::todo::read::read_bounded;
use crate::{
    domain::{settings::Values, todo::Source},
    external::status_file,
};
use serde::Deserialize;
use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Context {
    status: Option<PathBuf>,
    probe: Option<(String, PathBuf)>,
    budget: Duration,
}

impl Context {
    pub(crate) fn configured(paths: &Paths, values: &Values, socket: &Path) -> Self {
        let dir = values
            .get("ORCH_USER_TODO_STATUS_DIR")
            .map_or("", String::as_str);
        let bin = super::super::herdr_binary(|| values.get("ORCH_HERDR_BIN").cloned());
        Self {
            status: Some(status_file::directory(paths.claude.root(), dir)),
            probe: Some((bin, socket.into())),
            budget: Duration::from_millis(200),
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test(paths: &Paths, bin: String, budget: Duration) -> Self {
        Self {
            status: Some(status_file::directory(paths.claude.root(), "")),
            budget,
            probe: Some((bin, paths.claude.home().join("fake.sock"))),
        }
    }

    pub(crate) fn checks(&self) -> Checks<'_> {
        Checks {
            context: self,
            end: Instant::now() + self.budget,
            remaining: 8,
        }
    }
}

pub(crate) struct Checks<'a> {
    context: &'a Context,
    end: Instant,
    remaining: u8,
}

impl Checks<'_> {
    fn parked(&self, agent: &Value) -> io::Result<bool> {
        let Some(dir) = &self.context.status else {
            return Ok(false);
        };
        let Some(file) = status_file::filename(text(agent, "workspace_id")) else {
            return Ok(false);
        };
        let Some(data) = read_bounded(&dir.join(file), 256 * 1024)? else {
            return Ok(false);
        };
        let raw = std::str::from_utf8(&data).map_err(io::Error::other)?;
        Ok(Source::waits(raw).is_none())
    }

    pub(crate) fn remaining(&self) -> u8 {
        self.remaining
    }

    fn cancelled(&mut self, paths: &Paths, agent: &Value) -> io::Result<bool> {
        let Some((bin, socket)) = &self.context.probe else {
            return Ok(false);
        };
        if !matches!(text(agent, "agent_status"), "idle" | "done") {
            return Ok(false);
        }
        let pane = text(agent, "pane_id");
        let age = state(paths, pane)
            .metadata()?
            .modified()?
            .elapsed()
            .unwrap_or_default();
        if age < Duration::from_secs(2) {
            return Ok(false);
        }
        let timeout = self.end.saturating_duration_since(Instant::now());
        if timeout.is_zero() || self.remaining == 0 {
            return Ok(false);
        }
        self.remaining -= 1;
        let command = subprocess::Exec::cmd(bin)
            .env("HERDR_SOCKET_PATH", socket)
            .args(["pane", "read", pane, "--source", "visible", "--ansi"]);
        let bytes = super::super::command::read(command, timeout).map_err(io::Error::other)?;
        let screen = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        Ok(crate::domain::agents::composer::typed(screen).is_some())
    }
}

#[derive(Deserialize)]
struct Record {
    pid: i32,
    session: String,
    mark: Value,
    questions: Vec<String>,
}

impl Checks<'_> {
    pub(crate) fn read(&mut self, paths: &Paths, agent: &Value) -> io::Result<Vec<String>> {
        let pane = text(agent, "pane_id");
        if !valid_pane(pane) || text(agent, "agent") != "claude" {
            return Ok(vec![]);
        }
        let Some(data) = read_bounded(&state(paths, pane), 256 * 1024)? else {
            return Ok(vec![]);
        };
        let record: Record = serde_json::from_slice(&data)?;
        let id = text(&agent["agent_session"], "value");
        if !id.is_empty() && id != record.session {
            return Ok(vec![]);
        }
        if !record.is_current(paths)?
            || self.parked(agent)?
            || self.cancelled(paths, agent).unwrap_or(false)
        {
            return Ok(vec![]);
        }
        Ok(record.questions)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LiveSession {
    session_id: String,
    proc_start: Option<Value>,
    started_at: Option<Value>,
}

impl Record {
    fn is_current(&self, paths: &Paths) -> io::Result<bool> {
        let invalid = || io::Error::other("invalid question session");
        let pid = Pid::from_raw(self.pid)
            .filter(|_| self.pid > 0)
            .ok_or_else(invalid)?;
        if self.mark.is_null() || self.session.is_empty() {
            return Err(invalid());
        }
        match test_kill_process(pid) {
            Ok(()) => {}
            Err(rustix::io::Errno::SRCH) => return Ok(false),
            Err(err) => return Err(err.into()),
        }
        let path = paths.claude.sessions().join(format!("{}.json", self.pid));
        let data = read_bounded(&path, 65536)?.ok_or_else(invalid)?;
        let live: LiveSession = serde_json::from_slice(&data)?;
        let mark = live.proc_start.or(live.started_at).ok_or_else(invalid)?;
        Ok(live.session_id == self.session && mark == self.mark)
    }
}
