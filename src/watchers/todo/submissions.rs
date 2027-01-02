mod failures;
use super::{Alert, BTreeMap, Path, Result, State, Status, watch};
use crate::{
    external::{agents::Client, todo::live},
    watchers::{Error, Paths, values},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, path::PathBuf, time::Duration};

#[derive(Serialize, Deserialize)]
struct Submission {
    id: String,
    key: String,
    item_id: String,
    architect: String,
    text: String,
    answer: String,
    #[serde(default)]
    generation: Value,
    #[serde(default)]
    delivered_at: Option<Value>,
    #[serde(default)]
    discarded: bool,
    #[serde(flatten)]
    other: BTreeMap<String, Value>,
}
impl Submission {
    fn read(path: &Path) -> Result<Self> {
        let row: Self = serde_json::from_str(&watch::read(path, 65536)?)?;
        if row.item_id != format!("{}.md\0{}", row.architect, row.text)
            || row.architect.contains('/')
            || row.answer.chars().count() > 512
            || row.answer.trim().is_empty()
            || !row
                .id
                .strip_prefix("todo-")
                .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit()))
            || path.file_stem() != Some(row.key.as_ref())
        {
            return Err(Error::Invalid("invalid panel submission".into()));
        }
        Ok(row)
    }
    fn current(&self, generation: &Value) -> bool {
        !self.discarded
            && (self.generation.is_null()
                || self.generation.as_f64() == generation.as_f64() && generation.is_number())
    }
    fn stale(&self, data: &Value, next: &State, status: Option<&Status>) -> bool {
        !self.current(&data["first_seen"][&self.item_id])
            || !next.active.contains_key(&self.item_id)
            || matches!(status, Some(Status::Parked))
    }
    fn discarded_alert(&self) -> Alert {
        Alert::start(&format!(
            "TODO READFAIL answer discarded: {}: {} = {} (status item changed before delivery)",
            self.architect, self.text, self.answer
        ))
    }
    fn event(&self, owner: &str) -> Alert {
        let mut a = Alert::start(&format!(
            "TODO ANSWER owner={owner} id={} architect={}: {} = {}",
            self.id, self.architect, self.text, self.answer
        ));
        if let Some(device) = self.other.get("origin").and_then(|v| v["device"].as_str()) {
            a.text.push_str(" (from ");
            a.text.push_str(device);
            a.text.push(')');
        }
        a.owner = Some(owner.into());
        a
    }
}
fn records(root: &Path) -> Result<Vec<PathBuf>> {
    let paths = watch::batch(&root.join("todo-answers"), "json")?;
    if paths.len() > 200 {
        return Err(Error::Invalid("panel exceeds 200 submissions".into()));
    }
    Ok(paths)
}
mod routing;
pub(super) use routing::directory;
use routing::owners;
pub(super) fn collect(
    root: &Path,
    old: &State,
    next: &mut State,
    state: &Path,
    snapshot: &super::questions::Snapshot,
    now: i64,
) -> Result<Vec<Alert>> {
    let data = super::panel::load(state)?;
    let files = records(root)?;
    let cfg = values()?;
    let gap = cfg["ORCH_WAIT_REPEAT_S"].parse().unwrap_or(1800);
    let names = routing::live_names(&files, &cfg);
    let mut alerts = vec![];
    for path in files {
        let mut row = Submission::read(&path)?;
        if row.delivered_at.is_some() {
            continue;
        }
        let id = &row.item_id;
        let status = snapshot.statuses.get(&format!("{}.md", row.architect));
        if row.stale(&data, next, status) {
            alerts.push(row.discarded_alert());
            next.since.insert(format!("discard:{id}"), now);
            continue;
        }
        next.since.insert(format!("pending:{id}"), now);
        if !matches!(status, Some(Status::Active(_))) {
            row.failure(&path, Some("status item is unavailable"))?;
            continue;
        }
        if let Some(owner) = row.resolve(&path, &names)? {
            row.refresh(&path, live::wait_reason(snapshot.agents.as_deref(), owner))?;
            route(&row, owner, old, next, &mut alerts, now);
        } else {
            failures::record(&row.architect, old, next, &mut alerts, now, gap);
        }
    }
    failures::recovered(old, next, &mut alerts);
    Ok(alerts)
}
fn route(
    row: &Submission,
    owner: &str,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
    now: i64,
) {
    let key = format!("answer:{}:{owner}", row.id);
    let at = old.since.get(&key).copied();
    if at.is_none_or(|at| now - at >= 3660) {
        alerts.push(row.event(owner));
        next.since.insert(key, now);
    } else {
        next.since.insert(key, at.unwrap_or(now));
    }
}
pub(crate) fn deliver(paths: &Paths, a: &Alert, message: &str, now: i64) -> Result<bool> {
    let root = paths.claude.root().join("coordinator");
    let cfg = values()?;
    let directory = |key: &str, name: &str| directory(&root, &cfg, key, name);
    let names = owners(&cfg);
    let questions = directory("ORCH_USER_QUESTIONS_DIR", "questions");
    let _guard = watch::lock(&questions, ".answers")?;
    let state = paths
        .claude
        .runtime_file(directory("ORCH_USER_TODO_STATE", "user-todo.state.json"));
    let data = super::panel::read_state(&state)?;
    for path in records(&root)? {
        let mut row = Submission::read(&path)?;
        if !a.text.contains(&format!(" id={} ", row.id)) {
            continue;
        }
        if row.delivered_at.is_some() || !row.current(&data["first_seen"][&row.item_id]) {
            return Ok(true);
        }
        let Some(owner) = row.resolve(&path, &names)? else {
            names?;
            return Ok(false);
        };
        if row.event(owner) != *a {
            return Ok(true);
        }
        if row.waiting(&path, paths.claude.root(), &cfg, owner)? {
            return Ok(false);
        }
        row.send(&path, paths, a, message, now)?;
        return Ok(true);
    }
    Ok(true)
}
pub(super) fn prune(root: &Path, state: &State, now: i64) -> Result<()> {
    for path in records(root)? {
        let row = Submission::read(&path)?;
        if row
            .delivered_at
            .as_ref()
            .and_then(Value::as_f64)
            .is_some_and(|at| at + 3600. < Duration::from_secs(now.unsigned_abs()).as_secs_f64())
            || state
                .since
                .contains_key(&format!("discard:{}", row.item_id))
        {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}
