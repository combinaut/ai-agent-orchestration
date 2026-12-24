use super::{Paths, Result, Snapshot, State, Store, watch};
use crate::{external::agents::signals::Store as Signals, watchers::Error};
use serde_json::Value;
use std::{fs, path::Path, time::Duration};
pub(super) fn after_save(
    db: &Store,
    old: &State,
    paths: &Paths,
    s: &Snapshot,
    now: i64,
) -> Result<()> {
    for name in &s.closed {
        let saved = old
            .active
            .iter()
            .any(|(k, v)| k.starts_with("pane:") && v.split_whitespace().next() == Some(name));
        if !saved && !s.roster.rows.iter().any(|r| r.pane == *name) {
            remove(&db.dir.join("closed").join(name))?;
        }
    }
    let root = paths.claude.root().join("coordinator");
    let dir = root.join("worker-signals");
    if !dir.is_dir() || !s.roster.owners_known {
        return Ok(());
    }
    let panel = match s.cfg["ORCH_USER_QUESTIONS_DIR"].as_str() {
        "" => root.join("questions"),
        p => p.into(),
    };
    let Some(work) = live_work(s) else {
        return Ok(());
    };
    let _guard = watch::lock(&panel, ".answers")?;
    let signals = Signals { dir, panel };
    for path in watch::batch(&signals.dir, "json")? {
        let row = read_signal(&path)?;
        clean(
            &signals,
            &path,
            row,
            &work,
            Duration::from_secs(now.unsigned_abs()).as_secs_f64(),
        )?;
    }
    Ok(())
}
fn read_signal(path: &Path) -> Result<Value> {
    let text = watch::read(path, crate::domain::agents::signals::RECORD_BYTES)?;
    Ok(serde_json::from_str(&text)?)
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
fn clean(store: &Signals, path: &Path, mut row: Value, work: &Live, now: f64) -> Result<()> {
    if row["at"].as_f64().is_none_or(|t| t > now) {
        return Ok(());
    }
    let (Some(pane), Some(space), Some(owner)) = (
        row["pane"].as_str(),
        row["workspace"].as_str(),
        row["owner"].as_str(),
    ) else {
        return Ok(());
    };
    let live = work
        .get(pane)
        .is_some_and(|(ws, o)| ws == space && o == owner);
    if row["kind"] == "question" {
        return question(store, path, &row, live, now);
    }
    if !matches!(row["kind"].as_str(), Some("done" | "heartbeat")) {
        return Ok(());
    }
    if !live {
        return remove(path);
    }
    let Some(events) = row["done_events"].as_array_mut() else {
        return Ok(());
    };
    let n = events.len();
    events.retain(|e| e["at"].as_f64().is_some_and(|t| now - t <= 3600.));
    if events.len() != n {
        watch::atomic(path, &serde_json::to_vec(&row)?)?;
    }
    Ok(())
}
fn question(store: &Signals, path: &Path, row: &Value, live: bool, now: f64) -> Result<()> {
    let Some(id) = row["id"].as_str() else {
        return Ok(());
    };
    if crate::domain::agents::signals::validate(id).is_err()
        || path.file_stem() != Some(id.as_ref())
    {
        return Ok(());
    }
    let deadline = row["deadline"].as_f64().unwrap_or_default();
    if live
        && ((row["cleanup"] != true && now <= deadline + 3600.)
            || (row["resume_answer"].is_string() && now < deadline))
    {
        return Ok(());
    }
    store
        .clear_panel(id)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    remove(&store.panel.join(format!("{id}.remind")))?;
    remove(&path.with_extension("answer"))?;
    remove(path)
}

type Live = std::collections::BTreeMap<String, (String, String)>;
fn live_work(s: &Snapshot) -> Option<Live> {
    use crate::{domain::agents::Herdr, external::agents::Client};
    let client = Client::new(
        &s.cfg,
        Some(std::time::Instant::now() + Duration::from_secs(8)),
    );
    let panes = client.query(&["pane", "list"]).ok()?;
    let spaces = client.query(&["workspace", "list"]).ok()?;
    let mut map = Live::new();
    for pane in panes["panes"].as_array()? {
        let ws = pane["workspace_id"].as_str()?;
        let row = spaces["workspaces"]
            .as_array()?
            .iter()
            .find(|w| w["workspace_id"] == ws)?;
        let owner = row["tokens"]["owner"].as_str().unwrap_or_default();
        map.insert(pane["pane_id"].as_str()?.into(), (ws.into(), owner.into()));
    }
    Some(map)
}
