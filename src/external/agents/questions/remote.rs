use super::{Paths, Pid, Value, process_mark, session, state, text, valid_pane};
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
    if record.pid <= 0 || Pid::from_raw(record.pid).is_none() || record.mark.is_null() {
        return Err(io::Error::other("invalid question"));
    }
    let Some(live) = session(paths, record.pid) else {
        return Ok(vec![]);
    };
    if text(&live, "sessionId") != record.session || process_mark(&live) != Some(&record.mark) {
        return Ok(vec![]);
    }
    Ok(record.questions)
}
