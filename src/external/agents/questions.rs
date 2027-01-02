use super::{Client, Result, Value, env, io};
use crate::{
    domain::agents::{start::valid_pane, text},
    external::{claude_session::process_mark, watch},
    paths::Paths,
};
use rustix::process::{Pid, test_kill_process};
use serde_json::json;
use std::{
    fs,
    io::Read,
    path::PathBuf,
    time::{Duration, Instant},
};

fn state(paths: &Paths, pane: &str) -> PathBuf {
    paths.orch.state("questions").join(format!("{pane}.json"))
}

pub(crate) fn recorded(pane: &str) -> Result<bool> {
    if !valid_pane(pane) {
        return Err(super::Error::Invalid("invalid pane ID"));
    }
    let paths = Paths::from_env().map_err(|e| io::Error::other(e.to_string()))?;
    Ok(state(&paths, pane).try_exists()?)
}

fn session(paths: &Paths, pid: i32) -> Option<Value> {
    test_kill_process(Pid::from_raw(pid)?).ok()?;
    let path = paths.claude.sessions().join(format!("{pid}.json"));
    serde_json::from_str(&watch::read(&path, 65536).ok()?).ok()
}

fn caller(paths: &Paths, id: &str) -> Result<Option<Value>> {
    let client = Client::with_bin(String::new(), Some(Instant::now() + Duration::from_secs(1)));
    Ok(super::caller::ancestors(&client)?
        .into_iter()
        .find_map(|pid| {
            let record = session(paths, i32::try_from(pid).ok()?)?;
            let mark = process_mark(&record)?;
            (record["sessionId"] == id).then(|| json!({"pid":pid,"mark":mark,"session":id}))
        }))
}

fn questions(input: &Value) -> Vec<String> {
    input["tool_input"]["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .take(4)
        .map(|row| {
            text(row, "question")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|q| !q.is_empty())
        .collect()
}

pub(crate) fn hook() -> Result<()> {
    let mut data = Vec::new();
    io::stdin().take(256 * 1024).read_to_end(&mut data)?;
    let input: Value = serde_json::from_slice(&data)?;
    let id = text(&input, "session_id");
    if id.is_empty() || input.get("agent_id").is_some() {
        return Ok(());
    }
    let paths = Paths::from_env().map_err(|e| io::Error::other(e.to_string()))?;
    let event = text(&input, "hook_event_name");
    if event == "UserPromptSubmit" {
        crate::external::inbox::submit(&paths, id, text(&input, "prompt"));
    }
    let Some(pane) = env::var("HERDR_PANE_ID").ok().filter(|p| valid_pane(p)) else {
        return Ok(());
    };
    let path = state(&paths, &pane);
    if event == "SessionStart" {
        match input["source"].as_str() {
            Some("clear") => {
                watch::bind::renew(&paths, id, true);
            }
            Some("resume") if watch::bind::renew(&paths, id, false) => super::restore::detach(id)?,
            _ => {}
        }
    }
    if event == "PreToolUse" && input["tool_name"] == "AskUserQuestion" {
        return record(&paths, &path, id, &input);
    }
    clear(&path, id, event, &input)
}

fn record(paths: &Paths, path: &std::path::Path, id: &str, input: &Value) -> Result<()> {
    let Some(mut record) = caller(paths, id)? else {
        return Ok(());
    };
    record["tool"] = input["tool_use_id"].clone();
    record["questions"] = json!(questions(input));
    fs::create_dir_all(paths.orch.state("questions"))?;
    super::super::publish::replace_synced(
        &paths.orch.state("questions"),
        path,
        &serde_json::to_vec(&record)?,
    )?;
    Ok(())
}

fn clear(path: &std::path::Path, id: &str, event: &str, input: &Value) -> Result<()> {
    if let Ok(data) = watch::read(path, 256 * 1024) {
        let record: Value = serde_json::from_str(&data)?;
        if event == "SessionStart"
            || record["session"] == id
                && (matches!(
                    event,
                    "SessionEnd" | "Stop" | "StopFailure" | "UserPromptSubmit"
                ) || record["tool"] == input["tool_use_id"])
        {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn pending_read_only(paths: &Paths, agent: &Value) -> Option<Value> {
    let pane = text(agent, "pane_id");
    if !valid_pane(pane) || agent["agent"] != "claude" {
        return None;
    }
    let path = state(paths, pane);
    let data = watch::read(&path, 256 * 1024).ok()?;
    let record: Value = serde_json::from_str(&data).ok()?;
    let id = &agent["agent_session"]["value"];
    if id.is_string() && id != &record["session"] {
        return None;
    }
    let live = session(paths, i32::try_from(record["pid"].as_i64()?).ok()?)?;
    if live["sessionId"] != record["session"] || process_mark(&live)? != &record["mark"] {
        return None;
    }
    Some(record)
}

fn pending(paths: &Paths, agent: &Value, deadline: Instant) -> Option<Value> {
    let record = pending_read_only(paths, agent)?;
    let pane = text(agent, "pane_id");
    let stale = matches!(agent["agent_status"].as_str(), Some("idle" | "done"))
        && cancelled(&state(paths, pane), pane, deadline);
    (!stale).then_some(record)
}

fn apply_pending(agents: &mut [Value], mut check: impl FnMut(&Value) -> Option<Value>) {
    for agent in agents {
        if let Some(record) = check(agent) {
            agent["agent_status"] = json!("blocked");
            agent["orch_questions"] = record["questions"].clone();
        }
    }
}

#[cfg(feature = "remote")]
pub(crate) mod remote;

pub(crate) fn overlay(agents: &mut [Value]) {
    let Ok(paths) = Paths::from_env() else { return };
    let deadline = Instant::now() + Duration::from_millis(200);
    apply_pending(agents, |agent| pending(&paths, agent, deadline));
}

fn cancelled(path: &std::path::Path, pane: &str, deadline: Instant) -> bool {
    let timeout = deadline.saturating_duration_since(Instant::now());
    if timeout.is_zero() {
        return false;
    }
    let age = path
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok());
    if age.is_none_or(|age| age < Duration::from_secs(2)) {
        return false;
    }
    let bin = super::herdr_binary(|| env::var("ORCH_HERDR_BIN").ok());
    let command =
        subprocess::Exec::cmd(bin).args(["pane", "read", pane, "--source", "visible", "--ansi"]);
    let Ok(bytes) = super::command::read(command, timeout) else {
        return false;
    };
    let frame = String::from_utf8_lossy(&bytes);
    if crate::domain::agents::composer::typed(&frame).is_some() {
        let _ = fs::remove_file(path);
        return true;
    }
    false
}

#[test]
fn expired_fallback_budget_keeps_hook_state() {
    let path = tempfile::NamedTempFile::new().unwrap();
    assert!(!cancelled(path.path(), "p", Instant::now()));
}
