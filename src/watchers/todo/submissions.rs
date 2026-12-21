use super::{Alert, BTreeMap, Path, PathBuf, Result, State, Status, watch};
use crate::{
    domain::settings::Values,
    external::agents::Client,
    watchers::{Error, Paths, values},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, time::Duration};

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
    fn event(&self, owner: &str) -> Alert {
        let mut a = Alert::start(&format!(
            "TODO ANSWER owner={owner} id={} architect={}: {} = {}",
            self.id, self.architect, self.text, self.answer
        ));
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
use routing::{directory, owners, present};
pub(super) fn collect(
    root: &Path,
    old: &State,
    next: &mut State,
    data: &Value,
    rows: &BTreeMap<String, Status>,
    now: i64,
) -> Result<Vec<Alert>> {
    let files = records(root)?;
    if files.is_empty() {
        return Ok(vec![]);
    }
    let names = owners(&values()?).unwrap_or_default();
    let mut alerts = vec![];
    for path in files {
        let row = Submission::read(&path)?;
        if row.delivered_at.is_some() {
            continue;
        }
        let id = &row.item_id;
        if !row.current(&data["first_seen"][id]) || !next.active.contains_key(id) {
            alerts.push(Alert::start(&format!(
                "TODO READFAIL answer discarded: {}: {} = {} (status item changed before delivery)",
                row.architect, row.text, row.answer
            )));
            next.since.insert(format!("discard:{id}"), now);
            continue;
        }
        next.since.insert(format!("pending:{id}"), now);
        if !matches!(
            rows.get(&format!("{}.md", row.architect)),
            Some(Status::Active(_))
        ) {
            continue;
        }
        let owner = names.get(&row.architect);
        route(&row, owner, old, next, &mut alerts, now);
    }
    Ok(alerts)
}
fn route(
    row: &Submission,
    owner: Option<&String>,
    old: &State,
    next: &mut State,
    alerts: &mut Vec<Alert>,
    now: i64,
) {
    let failure = format!("failure:{}", row.architect);
    let Some(owner) = owner else {
        let at = old.since.get(&failure).copied();
        let due = at.is_none_or(|at| now - at >= 1800);
        if due && !next.since.contains_key(&failure) {
            alerts.push(Alert::start(&format!(
                "TODO READFAIL answer:{}: no live architect named {}",
                row.architect, row.architect
            )));
        }
        next.since
            .insert(failure, if due { now } else { at.unwrap_or(now) });
        return;
    };
    if old.since.contains_key(&failure) {
        alerts.push(Alert::clear(&format!(
            "TODO READ RECOVERED answer:{}: no live architect named {}",
            row.architect, row.architect
        )));
    }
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
    let names = owners(&cfg)?;
    let _guard = watch::lock(
        &directory("ORCH_USER_QUESTIONS_DIR", "questions"),
        ".answers",
    )?;
    let state = directory("ORCH_USER_TODO_STATE", "user-todo.state.json");
    let data: Value = serde_json::from_str(&watch::read(&state, 8 * 1024 * 1024)?)?;
    for path in records(&root)? {
        let mut row = Submission::read(&path)?;
        if !a.text.contains(&format!(" id={} ", row.id)) {
            continue;
        }
        let Some(owner) = names.get(&row.architect) else {
            return Ok(false);
        };
        if row.delivered_at.is_some()
            || !row.current(&data["first_seen"][&row.item_id])
            || row.event(owner) != *a
        {
            return Ok(true);
        }
        if !present(&directory("ORCH_USER_TODO_STATUS_DIR", "status"), &row)? {
            return Ok(false);
        }
        watch::send(paths, &format!("architect-{owner}"), message)?;
        row.delivered_at = Some(now.into());
        watch::atomic(&path, &serde_json::to_vec(&row)?)?;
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
