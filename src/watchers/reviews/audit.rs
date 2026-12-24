mod local;
use super::{
    Alert, BTreeMap, Error, Mode, Paths, Poll, Result, Scope, State, Store, conditions, for_page,
    github, pulls, values,
};
use crate::{
    domain::{agents::Herdr, settings::Values},
    external::{
        agents,
        watch::{files, roster::field},
    },
};
use serde_json::json;
use std::{
    path::Path,
    time::{Duration, Instant},
};
type Lines = BTreeMap<String, String>;
type Sources = BTreeMap<String, Result<Lines>>;
pub(super) fn scan(db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    let cfg = values()?;
    let mut sources = Sources::new();
    sources.insert("herdr".into(), workspaces(&cfg));
    let slots = match cfg["ORCH_HEAVY_SLOTS_DIR"].as_str() {
        "" => paths.slot_dir(),
        s => s.into(),
    };
    sources.insert("slots".into(), read_slots(&slots));
    let status = crate::external::status_file::directory(
        paths.claude.root(),
        &cfg["ORCH_USER_TODO_STATUS_DIR"],
    );
    let scope = pulls::scope(&cfg, &status);
    if let Ok(work) = &scope
        && let Some(error) = &work.owner_error
    {
        sources.insert("owners".into(), Err(Error::Invalid(error.clone())));
    }
    if let Ok(work) = &scope {
        for root in &work.clones {
            let mut lines = Lines::new();
            let result = local::repository(Path::new(root), &cfg, &mut lines);
            sources.insert(format!("git:{root}"), result.map(|()| lines));
        }
    }
    sources.insert("github".into(), scope.and_then(|work| prs(&cfg, &work)));
    let (state, events) = step(old, sources);
    db.save(Mode::Audit, state, &events, now)
}
fn workspaces(cfg: &Values) -> Result<Lines> {
    let client = agents::Client::new(cfg, Some(Instant::now() + Duration::from_secs(12)));
    let data = client
        .query(&["workspace", "list"])
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let rows = data["workspaces"]
        .as_array()
        .ok_or_else(|| Error::Invalid("workspaces not a list".into()))?;
    Ok(rows
        .iter()
        .filter(|r| r["agent_status"] == "blocked")
        .map(|r| {
            let id = field(r, "workspace_id");
            let label = field(r, "label").chars().take(60).collect::<String>();
            (id.clone(), format!("BLOCKED worker {id} {label}"))
        })
        .collect())
}
fn read_slots(dir: &Path) -> Result<Lines> {
    let mut lines = Lines::new();
    for path in files(dir)? {
        local::slot(&path, &mut lines)?;
    }
    Ok(lines)
}
fn prs(cfg: &Values, scope: &Scope) -> Result<Lines> {
    let mut poll = Poll::new(cfg, github::now().after(1650.))?;
    let mut rows = BTreeMap::new();
    for q in &scope.queries {
        for_page(&mut rows, poll.search(q)?)?;
    }
    poll.gates(&mut rows, &scope.clones);
    let mut lines = Lines::new();
    for pr in rows.values() {
        let key = format!(
            "{}#{}",
            field(&pr["repository"], "nameWithOwner"),
            pr["number"]
        );
        let facts = conditions::facts(pr, Mode::Audit, &cfg["ORCH_BOT_REVIEWER_LOGIN"])?;
        lines.extend(
            facts
                .into_iter()
                .map(|(kind, detail)| (format!("{key}:{kind}"), format!("{kind} {key} {detail}"))),
        );
    }
    Ok(lines)
}
fn step(old: &State, mut sources: Sources) -> (State, Vec<Alert>) {
    let mut next = State {
        seq: old.seq,
        before: json!({"sources":{},"unreadable":{}}),
        ..State::default()
    };
    let mut events = vec![];
    let missing = sources.get("github").is_some_and(Result::is_err);
    for name in old.before["sources"]
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::keys)
    {
        if !name.starts_with("git:") || sources.contains_key(name) {
            continue;
        }
        if missing {
            preserve(name, old, &mut next);
        } else {
            sources.insert(name.clone(), Ok(Lines::new()));
        }
    }
    for (name, read) in sources {
        match read {
            Ok(lines) => success(&name, lines, old, &mut next, &mut events),
            Err(e) => failure(&name, &e, old, &mut next, &mut events),
        }
    }
    (next, events)
}
fn failure(name: &str, e: &Error, old: &State, next: &mut State, events: &mut Vec<Alert>) {
    let line = format!(
        "READFAIL {name}: {}",
        e.to_string().chars().take(200).collect::<String>()
    );
    if old.before["unreadable"][name].is_null() {
        events.push(Alert::start(&line));
    }
    next.before["unreadable"][name] = line.into();
    preserve(name, old, next);
}
fn preserve(name: &str, old: &State, next: &mut State) {
    if old.before["sources"][name].is_null() {
        return;
    }
    next.before["sources"][name] = old.before["sources"][name].clone();
    next.active.extend(
        old.active
            .iter()
            .filter(|(k, _)| k.split_once('\0').is_some_and(|(s, _)| s == name))
            .map(|(k, v)| (k.clone(), v.clone())),
    );
}
fn success(name: &str, lines: Lines, old: &State, next: &mut State, events: &mut Vec<Alert>) {
    if !old.before["unreadable"][name].is_null() {
        events.push(Alert::clear(&format!("{name} READFAIL cleared")));
    }
    let baseline = old.before["sources"][name].is_null();
    if baseline {
        events.push(Alert::start(&format!(
            "AUDIT BASELINE {name} [{} active lines; see audit.json before.sources]",
            lines.len()
        )));
    }
    let mut texts = lines.values().collect::<Vec<_>>();
    texts.sort();
    next.before["sources"][name] = json!(texts);
    let prefix = format!("{name}\0");
    for (k, v) in lines {
        let key = format!("{prefix}{k}");
        if !baseline && old.active.get(&key) != Some(&v) {
            events.push(Alert::start(&v));
        }
        next.active.insert(key, v);
    }
    for (k, v) in &old.active {
        if k.starts_with(&prefix) && !next.active.contains_key(k) {
            events.push(Alert::clear(&format!("CLEARED {v}")));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_recovery() {
        let rows = |result| BTreeMap::from([("herdr".into(), result)]);
        let (old, _) = step(
            &State::default(),
            rows(Ok(Lines::from([("w".into(), "BLOCKED worker w x".into())]))),
        );
        let (failed, e) = step(&old, rows(Err(Error::Invalid("offline".into()))));
        assert_eq!(e.len(), 1);
        assert_eq!(failed.active, old.active);
        let (_, e) = step(&failed, rows(Ok(Lines::new())));
        assert_eq!(e.len(), 2);
        assert_eq!(e[1].text, "CLEARED BLOCKED worker w x");
    }
}
