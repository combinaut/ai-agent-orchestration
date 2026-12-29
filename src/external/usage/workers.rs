mod gemini;
use super::{ClaudePaths, files, probe};
use crate::Provider;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    path::Path,
    time::{Duration, Instant},
};

const MAX: usize = 100;
type Reading = (Option<String>, Option<u64>);
pub(crate) struct Worker {
    pub provider: Provider,
    pub name: String,
    pub workspace: String,
    pub model: String,
    pub tokens: Option<u64>,
}

fn session(row: &Value) -> Option<&str> {
    let s = row["agent_session"]["value"].as_str()?;
    (!s.is_empty() && !s.contains('/') && !matches!(s, "." | "..")).then_some(s)
}

fn provider(
    row: &Value,
    format: &crate::domain::agents::name_format::NameFormat,
) -> Option<Provider> {
    if row["agent_status"] != "working"
        || matches!(
            row["tokens"]["role"].as_str(),
            Some("architect" | "coordinator")
        )
    {
        return None;
    }
    if crate::domain::agents::architect::live_architect(row, format) {
        return None;
    }
    match row["agent"].as_str()? {
        "claude" => Some(Provider::Claude),
        "codex" => Some(Provider::Codex),
        "gemini" | "agy" => Some(Provider::Gemini),
        _ => None,
    }
}

fn database(path: &Path) -> Option<Connection> {
    if path.is_symlink() || !path.is_file() {
        return None;
    }
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(Duration::from_millis(100)).ok()?;
    db.progress_handler(1_000_000, Some(|| true)).ok()?;
    Some(db)
}

fn claude(paths: &ClaudePaths, id: &str) -> Reading {
    let path = paths.root().join("context-usage").join(id);
    let model = files::bounded_json(&path.with_extension("usage"), 32768)
        .and_then(|v| v["model"].as_str().map(str::to_owned));
    let tokens = fs::read_to_string(path.with_extension("tokens"))
        .ok()
        .and_then(|s| s.trim().parse().ok());
    (model, tokens)
}

fn codex(db: Option<&Connection>, id: &str) -> Option<Reading> {
    db?.query_row(
        "SELECT substr(model,1,256),tokens_used FROM threads WHERE id=?",
        [id],
        |r| {
            Ok((
                r.get(0)?,
                r.get::<_, Option<i64>>(1)?
                    .and_then(|n| u64::try_from(n).ok()),
            ))
        },
    )
    .ok()
}

fn label(v: &Value) -> String {
    v.as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .into()
}

pub(crate) fn workers(
    paths: &ClaudePaths,
    enabled: &[Provider],
    stop: &dyn Fn() -> bool,
) -> Option<Vec<Worker>> {
    let agents = probe::list("agent", stop)?;
    let format = crate::external::settings::name_format();
    let active: Vec<_> = agents["result"]["agents"]
        .as_array()?
        .iter()
        .filter_map(|r| Some((r, provider(r, &format)?)))
        .filter(|(_, p)| enabled.contains(p))
        .take(MAX + 1)
        .collect();
    if active.len() > MAX {
        return None;
    }
    if active.is_empty() {
        return Some(vec![]);
    }
    let spaces = probe::list("workspace", stop).unwrap_or_default();
    let labels = spaces["result"]["workspaces"].as_array().map(Vec::as_slice);
    Some(readings(paths, stop, active, labels))
}
fn readings(
    paths: &ClaudePaths,
    stop: &dyn Fn() -> bool,
    active: Vec<(&Value, Provider)>,
    labels: Option<&[Value]>,
) -> Vec<Worker> {
    let root = super::codex_home(paths.home());
    let db = active
        .iter()
        .any(|(_, p)| *p == Provider::Codex)
        .then(|| database(&root.join("state_5.sqlite")))
        .flatten();
    let store = paths.home().join(".gemini/antigravity-cli/conversations");
    let mut claimed: HashSet<_> = active
        .iter()
        .filter(|(_, p)| *p == Provider::Gemini)
        .filter_map(|(r, _)| session(r).map(str::to_owned))
        .collect();
    let mut folders = HashSet::new();
    let until = Instant::now() + Duration::from_secs(2);
    let expired = || stop() || Instant::now() >= until;
    let mut result = vec![];
    for (row, provider) in active {
        let reading = match (provider, session(row)) {
            _ if expired() => None,
            (Provider::Claude, Some(id)) => Some(claude(paths, id)),
            (Provider::Codex, Some(id)) => codex(db.as_ref(), id),
            (Provider::Gemini, Some(id)) => gemini::read(&store, id),
            (Provider::Gemini, None) => {
                gemini::folder(&store, row, &mut claimed, &mut folders, &expired)
            }
            _ => None,
        };
        result.push(worker(row, provider, labels, reading.unwrap_or_default()));
    }
    result
}

fn worker(
    row: &Value,
    provider: Provider,
    labels: Option<&[Value]>,
    (model, tokens): Reading,
) -> Worker {
    let workspace = labels
        .and_then(|l| l.iter().find(|s| s["workspace_id"] == row["workspace_id"]))
        .map_or_else(|| "unknown".into(), |s| label(&s["label"]));
    Worker {
        provider,
        name: label(&row["name"]),
        workspace,
        model: model
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| "unknown model".into()),
        tokens,
    }
}

#[test]
fn untagged_bare_usage_keeps_its_label() {
    let format = crate::domain::agents::name_format::NameFormat::parse("{name}", "::").unwrap();
    let mut row = serde_json::json!({
        "agent":"claude", "agent_status":"working", "name":"Tooling", "terminal_title_stripped":"Tooling"
    });
    let kind = provider(&row, &format).unwrap();
    assert_eq!(worker(&row, kind, None, (None, None)).name, "Tooling");
    row["tokens"] = serde_json::json!({"role":"architect"});
    assert!(provider(&row, &format).is_none());
}
