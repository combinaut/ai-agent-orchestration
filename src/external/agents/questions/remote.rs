use super::{Paths, Pid, Value, state, test_kill_process, text, valid_pane};
use crate::external::todo::read::read_bounded;
use serde::Deserialize;
use std::io;

#[derive(Deserialize)]
struct Record {
    pid: i32,
    session: String,
    mark: Value,
    questions: Vec<String>,
}

pub(crate) fn read(paths: &Paths, agent: &Value) -> io::Result<Vec<String>> {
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
    if !record.is_current(paths)? {
        return Ok(vec![]);
    }
    Ok(record.questions)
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
