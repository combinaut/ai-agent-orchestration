use super::{Error, Facts, bin, check, child};
use serde_json::Value;
use std::{
    io,
    time::{Duration, Instant},
};
use subprocess::Exec;

const LIMIT: Duration = Duration::from_secs(12);
const POLL: Duration = Duration::from_millis(200);

fn json(facts: &Facts, args: &[&str], deadline: Instant) -> Result<Value, Error> {
    let left = deadline.saturating_duration_since(Instant::now());
    let command = Exec::cmd(bin(facts))
        .args(args)
        .stdin(subprocess::Redirection::Null);
    let result = child::capture_command(command, left)?;
    check("herdr", &result)?;
    serde_json::from_slice(&result.stdout).map_err(|e| Error::Probe(e.to_string()))
}

fn reason(entry: &Value) -> &str {
    ["error", "stderr", "status"]
        .into_iter()
        .filter_map(|key| entry[key].as_str())
        .find(|s| !s.trim().is_empty())
        .unwrap_or("unknown plugin error")
}

fn completed(logs: &Value, log: &Value) -> Result<bool, Error> {
    let Some(entry) = logs["result"]["logs"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["log_id"] == *log)
    else {
        return Ok(false);
    };
    match entry["status"].as_str() {
        Some("succeeded") => Ok(true),
        Some("running") | None => Ok(false),
        _ => Err(Error::Probe(reason(entry).into())),
    }
}

fn invoke(facts: &Facts, id: &str, name: &str) -> Result<(), Error> {
    let deadline = Instant::now() + LIMIT;
    let result = json(facts, &["plugin", "action", "invoke", name], deadline)?;
    let log = &result["result"]["log"]["log_id"];
    if log.is_null() {
        return Err(Error::Probe("missing plugin log ID".into()));
    }
    while Instant::now() < deadline {
        let logs = json(facts, &["plugin", "log", "list", "--plugin", id], deadline)?;
        if completed(&logs, log)? {
            return Ok(());
        }
        std::thread::sleep(POLL.min(deadline.saturating_duration_since(Instant::now())));
    }
    Err(Error::Io(io::ErrorKind::TimedOut.into()))
}

fn failure(name: &str, error: &Error) -> Error {
    if matches!(error, Error::Io(e) if e.kind() == io::ErrorKind::TimedOut) {
        return Error::Probe(format!("{name} timed out after {} s", LIMIT.as_secs()));
    }
    let detail: String = error
        .to_string()
        .trim()
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect();
    Error::Probe(format!("{name} failed: {detail}"))
}

pub(super) fn action(facts: &Facts, id: &str, verb: &str) -> Result<(), Error> {
    let name = format!("{id}.{verb}");
    invoke(facts, id, &name).map_err(|e| failure(&name, &e))
}

#[test]
fn timeout_is_distinct_from_plugin_stderr() {
    let timeout = Error::Io(io::ErrorKind::TimedOut.into());
    assert_eq!(
        failure("start", &timeout).to_string(),
        "start timed out after 12 s"
    );
    let log = serde_json::json!({"status":"failed","stderr":"orch: no frame\nmore"});
    let error = Error::Probe(reason(&log).into());
    assert_eq!(
        failure("start", &error).to_string(),
        "start failed: orch: no frame"
    );
}
