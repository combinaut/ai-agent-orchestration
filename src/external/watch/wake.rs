use super::{Error, Result, Value, atomic, json, lock, native, read, roster};
use crate::{domain::agents::signals, external::settings, paths::Paths};
use std::{fs, path::Path, time::Duration};

pub(crate) fn resume(paths: &Paths, id: &str, alert: i64, now: i64) -> Result<bool> {
    if let Some(session) = id.strip_prefix("subagent:") {
        return super::subagents::deliver(paths, session, alert);
    }
    signals::validate(id).map_err(|e| Error::Invalid(e.to_string()))?;
    let cfg = settings::values().map_err(|e| Error::Invalid(e.to_string()))?;
    let root = paths.claude.root().join("coordinator");
    let panel = match cfg["ORCH_USER_QUESTIONS_DIR"].as_str() {
        "" => root.join("questions"),
        p => p.into(),
    };
    let path = root.join("worker-signals").join(format!("{id}.json"));
    let roster = roster::collect(&cfg)?;
    if !roster.owners_known {
        return Ok(false);
    }
    let _lock = lock(&panel, ".answers")?;
    if !path.try_exists()? {
        return Ok(true);
    }
    let record: Value = serde_json::from_str(&read(&path, 65536)?)?;
    if record["id"] != id || !record["resume_answer"].is_string() {
        return Ok(true);
    }
    let time = Duration::from_secs(now.unsigned_abs()).as_secs_f64();
    if record["deadline"].as_f64().is_none_or(|d| d <= time) {
        return Ok(true);
    }
    route(&path, record, &roster, alert)
}
fn route(path: &Path, record: Value, roster: &roster::Roster, alert: i64) -> Result<bool> {
    let Some(row) = roster.rows.iter().find(|r| {
        r.pane == record["pane"]
            && r.workspace == record["workspace"]
            && r.owner.as_deref().is_some_and(|o| record["owner"] == o)
    }) else {
        return Ok(true);
    };
    if row.provider != "codex" || row.session.is_empty() {
        return Ok(false);
    }
    if !matches!(row.status.as_str(), "idle" | "done") {
        return Ok(false);
    }
    if record["cleanup"] != true && !path.with_extension("answer").try_exists()? {
        return Ok(true);
    }
    deliver(path, record, &row.session, alert)?;
    Ok(true)
}
fn deliver(path: &Path, mut record: Value, session: &str, alert: i64) -> Result<()> {
    let id = roster::field(&record, "id");
    let answer = roster::field(&record, "resume_answer");
    let message = format!(
        "Answer ready for {id}. Read the running ask session's output with write_stdin and empty input, then continue. If you already read the answer, ignore this wake-up. If that session is no longer readable after a restart, use the recovery answer below instead.\nRecovery answer: {answer}\n[alert {alert}]"
    );
    native::codex(&json!({"session_id":session}), &message)?;
    if record["cleanup"] == true {
        fs::remove_file(path)?;
    } else {
        if let Some(obj) = record.as_object_mut() {
            obj.remove("resume_answer");
        }
        atomic(path, &serde_json::to_vec(&record)?)?;
    }
    Ok(())
}
