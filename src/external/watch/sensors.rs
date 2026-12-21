use super::{Connection, File, Path, PathBuf, Read, Value, files, json, read, roster::Agent};
use crate::paths::Paths;
use rusqlite::OpenFlags;
use std::{
    env,
    io::{Seek, SeekFrom},
};

pub(crate) struct Sensors {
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
        let pane = read(&self.claude.join("panes").join(&row.pane), 256).unwrap_or_default();
        let target = pane.trim();
        if !target.is_empty() && !target.contains('/') {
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
    fn codex(&self, id: &str) -> Option<Value> {
        let (path, model): (String, Option<String>) = self
            .db
            .as_ref()?
            .query_row(
                "SELECT rollout_path,model FROM threads WHERE id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()?;
        let path = Path::new(&path).canonicalize().ok()?;
        if !path.starts_with(self.codex.join("sessions").canonicalize().ok()?) {
            return None;
        }
        let mut file = File::open(path).ok()?;
        let offset = file.metadata().ok()?.len().saturating_sub(256 * 1024);
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut bytes = vec![];
        file.take(256 * 1024).read_to_end(&mut bytes).ok()?;
        let mut value = bytes.split(|c| *c == b'\n').rev().find_map(token_count)?;
        value["model"] = model.into();
        Some(value)
    }
}
fn database(home: &Path) -> Option<Connection> {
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
