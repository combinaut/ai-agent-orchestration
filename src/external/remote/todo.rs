mod stuck;

use crate::{
    domain::{
        agents::name_format::NameFormat,
        remote::todo::{TodoInputs, TodoSnapshot, project},
        settings::Values,
    },
    external::todo::read::{paths as todo_paths, read_queued, read_rows},
    paths::Paths,
};
use serde_json::Value;
use std::{
    collections::HashSet,
    path::Path,
    time::{Duration, SystemTime},
};

const WATCHER_STALE_SECS: u64 = 900;

pub(crate) fn collect(
    paths: &Paths,
    values: &Values,
    format: &NameFormat,
    live_agents: Option<&[Value]>,
    now_utc: u64,
) -> Result<TodoSnapshot, String> {
    let files = todo_paths(paths, values);
    let now_secs = Duration::from_secs(now_utc).as_secs_f64();
    let rows = read_rows(&files, now_secs).map_err(|e| e.to_string())?;
    let queued = read_queued(&files.queue).unwrap_or_default();
    let queued_item_ids: HashSet<String> = queued
        .iter()
        .filter_map(|r| r["item_id"].as_str().map(str::to_owned))
        .collect();
    let watch_dir = paths.orch.state("watchers");
    let watcher_stale_utc = stale_heartbeat(&watch_dir.join("todo.heartbeat"), now_utc);
    let stuck = stuck::collect(&watch_dir.join("workers.json"), live_agents, now_utc);
    Ok(project(&TodoInputs {
        open_rows: &rows.open,
        due_ids: &rows.due,
        snoozed: rows.snoozed,
        queued_item_ids: &queued_item_ids,
        stuck: &stuck,
        format,
        now_utc,
        watcher_stale_utc,
    }))
}

fn stale_heartbeat(path: &Path, now_utc: u64) -> Option<u64> {
    let modified = path.metadata().ok()?.modified().ok()?;
    let stamp = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs();
    (now_utc.saturating_sub(stamp) > WATCHER_STALE_SECS).then_some(stamp)
}

#[cfg(test)]
mod tests;
