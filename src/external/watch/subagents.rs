use super::{
    Alert, Connection, File, Path, PathBuf, Read, Result, Value, atomic, json, native, read,
    roster, sensors,
};
use crate::paths::Paths;
use std::{
    collections::BTreeMap,
    io::{Seek, SeekFrom},
};
type Done = BTreeMap<String, (String, f64)>;
const LIMIT: u64 = 256 * 1024;
fn root(paths: &Paths) -> PathBuf {
    std::env::var_os("CODEX_HOME").map_or_else(|| paths.claude.home().join(".codex"), PathBuf::from)
}
mod receipts;
use receipts::receipt;
fn lifecycle(
    root: &Path,
    path: &str,
    id: &str,
    parent: Option<&str>,
) -> Option<(String, jiff::Timestamp)> {
    let path = Path::new(path).canonicalize().ok()?;
    if !path.starts_with(root.join("sessions").canonicalize().ok()?) {
        return None;
    }
    let mut f = File::open(path).ok()?;
    let mut bytes = vec![];
    f.by_ref().take(LIMIT).read_to_end(&mut bytes).ok()?;
    let header: Value = serde_json::from_slice(bytes.split(|b| *b == b'\n').next()?).ok()?;
    let meta = &header["payload"];
    if header["type"] != "session_meta"
        || meta["id"] != id
        || parent
            .is_some_and(|p| meta["source"]["subagent"]["thread_spawn"]["parent_thread_id"] != p)
    {
        return None;
    }
    let offset = f.metadata().ok()?.len().saturating_sub(LIMIT);
    f.seek(SeekFrom::Start(offset)).ok()?;
    bytes.clear();
    f.take(LIMIT).read_to_end(&mut bytes).ok()?;
    completed(&bytes)
}
fn completed(bytes: &[u8]) -> Option<(String, jiff::Timestamp)> {
    for line in bytes.split(|b| *b == b'\n').rev().filter(|l| !l.is_empty()) {
        let row: Value = serde_json::from_slice(line).ok()?;
        if row["type"] != "event_msg" {
            continue;
        }
        let event = &row["payload"];
        let kind = event["type"].as_str()?;
        if kind == "task_complete" {
            return Some((
                event["turn_id"].as_str().filter(|s| !s.is_empty())?.into(),
                row["timestamp"].as_str()?.parse().ok()?,
            ));
        }
        if kind.starts_with("task_") || matches!(kind, "turn_aborted" | "error") {
            return None;
        }
    }
    None
}
fn done(db: &Connection, root: &Path, id: &str) -> Option<Done> {
    let path: String = db
        .query_row("SELECT rollout_path FROM threads WHERE id=?", [id], |r| {
            r.get(0)
        })
        .ok()?;
    let (_, end) = lifecycle(root, &path, id, None)?;
    let mut q=db.prepare("SELECT t.id,t.rollout_path FROM thread_spawn_edges e JOIN threads t ON t.id=e.child_thread_id WHERE e.parent_thread_id=? AND t.archived=0 AND t.updated_at>=? ORDER BY t.updated_at DESC LIMIT 65").ok()?;
    let rows = q
        .query_map(rusqlite::params![id, end.as_second()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .ok()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .ok()?;
    if rows.len() > 64 {
        return None;
    }
    Some(
        rows.into_iter()
            .filter_map(|(child, path)| {
                let mark = lifecycle(root, &path, &child, Some(id))?;
                (mark.1 > end).then_some((
                    child,
                    (
                        mark.0,
                        std::time::Duration::from_secs(mark.1.as_second().unsigned_abs())
                            .as_secs_f64()
                            + f64::from(mark.1.subsec_nanosecond()) / 1e9,
                    ),
                ))
            })
            .collect(),
    )
}
fn pending(paths: &Paths, row: &roster::Agent) -> Option<(Done, String)> {
    let session = &row.session;
    uuid::Uuid::parse_str(session).ok()?;
    let root = root(paths);
    let mut db = sensors::database(&root)?;
    db.progress_handler(1_000_000, Some(|| true)).ok()?;
    let done = done(&db, &root, session)?;
    let path = receipt(paths, &row.pane);
    let previous: Value = if path.try_exists().ok()? {
        serde_json::from_str(&read(&path, 65536).ok()?).ok()?
    } else {
        Value::Null
    };
    let ids = done
        .iter()
        .filter(|(key, v)| {
            previous["session"] != *session || previous["seen"][key.as_str()] != json!(v)
        })
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    (!ids.is_empty()).then_some((done, ids))
}
fn eligible(row: &roster::Agent) -> bool {
    row.provider == "codex" && row.owner.is_some() && matches!(row.status.as_str(), "idle" | "done")
}
pub(crate) fn check(paths: &Paths, roster: &roster::Roster, alerts: &mut Vec<Alert>, now: i64) {
    if let Err(e) = receipts::prune(paths, roster) {
        eprintln!("workers: wake receipts: {e}");
        return;
    }
    let candidates = roster
        .rows
        .iter()
        .filter(|r| eligible(r))
        .collect::<Vec<_>>();
    let offset = usize::try_from(now / 60).unwrap_or_default() % candidates.len().max(1);
    if let Some(r) = candidates
        .iter()
        .cycle()
        .skip(offset)
        .take(8.min(candidates.len()))
        .find(|r| pending(paths, r).is_some())
    {
        alerts.push(Alert {
            reason: "wake".into(),
            owner: None,
            text: format!("subagent:{}", r.session),
        });
    }
}
pub(super) fn deliver(paths: &Paths, session: &str, alert: i64) -> Result<bool> {
    let roster = roster::collect(&crate::watchers::values()?)?;
    if !roster.owners_known {
        return Ok(false);
    }
    let Some(row) = roster
        .rows
        .iter()
        .find(|r| eligible(r) && r.session == session)
    else {
        return Ok(true);
    };
    let Some((done, ids)) = pending(paths, row) else {
        return Ok(true);
    };
    let path = receipt(paths, &row.pane);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    native::codex(
        &json!({"session_id":session}),
        &format!(
            "Subagent completed while you were idle: {ids}. Read the completed subagent results with list_agents/wait_agent and continue. A wait timeout is not completion. If already handled, ignore this wake-up. [alert {alert}]"
        ),
    )?;
    atomic(
        &path,
        &serde_json::to_vec(&json!({"pane":row.pane,"session":session,"seen":done}))?,
    )?;
    Ok(true)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_later_start_or_abort_invalidates_completion() {
        let line = r#"{"type":"event_msg","timestamp":"2026-01-01T00:00:00Z","payload":{"type":"task_complete","turn_id":"t"}}"#;
        assert_eq!(completed(line.as_bytes()).unwrap().0, "t");
        for kind in ["task_started", "error", "turn_aborted"] {
            let next = json!({"type":"event_msg","payload":{"type":kind}});
            assert!(completed(format!("{line}\n{next}").as_bytes()).is_none());
        }
    }
}
