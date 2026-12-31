#[cfg(feature = "remote")]
mod model;
mod rollout;
use super::{Connection, File, Path, PathBuf, Read, Value, files, json, read, roster::Agent};
use crate::paths::Paths;
use rusqlite::OpenFlags;
use std::{
    env,
    io::{Seek, SeekFrom},
};

pub(crate) struct Sensors {
    starts: std::collections::BTreeMap<String, std::time::SystemTime>,
    claude: PathBuf,
    codex: PathBuf,
    db: Option<Connection>,
    pub cache: Value,
}
impl Sensors {
    pub(crate) fn new(paths: &Paths) -> Self {
        let codex = env::var_os("CODEX_HOME")
            .map_or_else(|| paths.claude.home().join(".codex"), PathBuf::from);
        let cache = read(&codex.join("models_cache.json"), 4 * 1024 * 1024)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let db = database(&codex);
        Self {
            starts: super::batch(&paths.claude.root().join("sessions"), "json")
                .unwrap_or_default()
                .iter()
                .filter_map(|p| start(p))
                .collect(),
            claude: paths.claude.root().join("context-usage"),
            codex,
            db,
            cache,
        }
    }
    pub(crate) fn reading(&self, row: &Agent) -> Value {
        if row.session.is_empty() || row.session.contains('/') {
            return Value::Null;
        }
        if row.provider == "codex" {
            return self.codex(&row.session).unwrap_or_default();
        }
        let path = self.claude.join("panes").join(&row.pane);
        let pane = read(&path, 256).unwrap_or_default();
        let target = pane.trim();
        if self.fresh(&path, &row.session) && !target.is_empty() && !target.contains('/') {
            let data = self.claude(target);
            if !data.is_null() {
                return data;
            }
        }
        self.claude(&row.session)
    }
    fn claude(&self, sid: &str) -> Value {
        let get = |suffix| read(&self.claude.join(format!("{sid}{suffix}")), 256).ok();
        let tokens = get(".tokens").and_then(|v| v.trim().parse::<u64>().ok());
        let remaining = get("").and_then(|v| v.trim().parse::<f64>().ok());
        if tokens.is_none() && remaining.is_none() {
            return Value::Null;
        }
        let window = get(".window").and_then(|v| v.trim().parse::<u64>().ok());
        json!({"tokens":tokens,"remaining":remaining,"window":window,"model":get(".model").map(|v|v.trim().to_owned())})
    }
    fn fresh(&self, path: &Path, id: &str) -> bool {
        let latest = ["", ".tokens", ".usage", ".window", ".model"]
            .iter()
            .filter_map(|ext| {
                self.claude
                    .join(format!("{id}{ext}"))
                    .metadata()
                    .ok()?
                    .modified()
                    .ok()
            })
            .chain(self.starts.get(id).copied())
            .max();
        latest.is_some_and(|t| {
            path.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|mtime| mtime > t)
        })
    }
    fn codex(&self, id: &str) -> Option<Value> {
        let root = self.codex.join("sessions").canonicalize().ok()?;
        let entry: Option<(String, Option<String>)> = self.db.as_ref().and_then(|db| {
            db.query_row(
                "SELECT rollout_path,model FROM threads WHERE id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
        });
        let (path, model) = entry.unwrap_or_default();
        let path = Path::new(&path)
            .canonicalize()
            .ok()
            .filter(|p| p.starts_with(&root))
            .or_else(|| rollout::locate(&root, id))?
            .canonicalize()
            .ok()?;
        if !path.starts_with(root) {
            return None;
        }
        let mut v = rollout::usage(&path, id, model)?;
        if v["window"].as_u64().unwrap_or_default() == 0 {
            v["window"] = effective(&v, &self.cache).into();
        }
        Some(v)
    }
}
fn effective(v: &Value, cache: &Value) -> Option<u64> {
    let model = v["model"].as_str()?;
    let row = cache["models"]
        .as_array()?
        .iter()
        .find(|r| r["slug"] == model)?;
    let pct = match &row["effective_context_window_percent"] {
        Value::Null => 100,
        p => p.as_u64().filter(|v| (1..=100).contains(v))?,
    };
    Some(row["context_window"].as_u64()?.checked_mul(pct)? / 100)
}
fn start(p: &Path) -> Option<(String, std::time::SystemTime)> {
    let d: Value = serde_json::from_str(&read(p, 65536).ok()?).ok()?;
    Some((
        d["sessionId"].as_str()?.to_owned(),
        std::time::UNIX_EPOCH
            .checked_add(std::time::Duration::from_millis(d["startedAt"].as_u64()?))?,
    ))
}
pub(crate) fn database(home: &Path) -> Option<Connection> {
    let path = files(home)
        .ok()?
        .into_iter()
        .filter_map(|p| {
            let n = p
                .file_name()?
                .to_str()?
                .strip_prefix("state_")?
                .strip_suffix(".sqlite")?
                .parse::<u32>()
                .ok()?;
            Some((n, p))
        })
        .max()?
        .1;
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(std::time::Duration::from_millis(100))
        .ok()?;
    Some(db)
}
fn token_count(line: &[u8]) -> Option<Value> {
    let event: Value = serde_json::from_slice(line).ok()?;
    if event["type"] != "event_msg" || event["payload"]["type"] != "token_count" {
        return None;
    }
    let info = &event["payload"]["info"];
    let tokens = info["last_token_usage"]["total_tokens"]
        .as_u64()
        .filter(|v| *v > 0)?;
    Some(json!({"tokens":tokens,"window":info["model_context_window"]}))
}
