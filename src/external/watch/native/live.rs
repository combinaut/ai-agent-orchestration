use super::{Path, Pid, Result, Value, invalid, process_mark, read, test_kill_process};
pub(super) fn live_pid(sessions: &Path, b: &Value) -> Result<i32> {
    let pid = b["pid"]
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .filter(|n| *n > 0)
        .ok_or_else(invalid)?;
    test_kill_process(Pid::from_raw(pid).ok_or_else(invalid)?).map_err(|_| invalid())?;
    let path = sessions.join(format!("{pid}.json"));
    let session: Value = serde_json::from_str(&read(&path, 65536)?)?;
    if b["session_id"].as_str().is_none_or(str::is_empty)
        || b["session_id"] != session["sessionId"]
        || !process_mark(&session).is_some_and(|mark| *mark == b["proc_start"])
        || b["socket"] != session["messagingSocketPath"]
    {
        return Err(invalid());
    }
    Ok(pid)
}

#[cfg(feature = "remote")]
pub(crate) fn claude(paths: &crate::paths::Paths, peer: &Value) -> bool {
    live_pid(&paths.claude.sessions(), peer).is_ok()
}
