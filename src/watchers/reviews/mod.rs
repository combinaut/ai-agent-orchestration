mod audit;
mod conditions;
use super::{
    Alert, Error, Mode, Paths, Result, State, Store, values,
    watch::pulls::{self, Poll, Scope},
};
use crate::external::github;
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn scan(mode: Mode, db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    let snap = collect(mode, old, paths)?;
    let (state, alerts) = step(old, &snap, now)?;
    db.save(mode, state, &alerts, now)?;
    if mode == Mode::Prs {
        for a in alerts {
            println!("{}", a.text);
        }
    }
    Ok(())
}
fn collect(mode: Mode, old: &State, paths: &Paths) -> Result<Snapshot> {
    let end = github::now().after(if mode == Mode::Audit { 1780. } else { 580. });
    let cfg = values()?;
    let status = match cfg["ORCH_USER_TODO_STATUS_DIR"].as_str() {
        "" => paths.claude.root().join("coordinator/status"),
        path => path.into(),
    };
    let scope = if mode == Mode::Prs {
        pulls::reviewer()?
    } else {
        pulls::scope(&cfg, &status)?
    };
    let mut poll = Poll::new(&cfg, end)?;
    let mut rows = BTreeMap::new();
    for query in &scope.queries {
        for_page(&mut rows, poll.search(query)?)?;
    }
    let local = if mode == Mode::Audit {
        audit::collect(&scope, &cfg, paths)?
    } else {
        departures(&mut poll, &mut rows, old)?
    };
    let snap = Snapshot {
        mode,
        scope,
        rows,
        bot: cfg["ORCH_BOT_REVIEWER_LOGIN"].clone(),
        local,
    };
    Ok(snap)
}
struct Snapshot {
    mode: Mode,
    scope: Scope,
    rows: BTreeMap<String, Value>,
    bot: String,
    local: BTreeMap<String, String>,
}
fn for_page(rows: &mut BTreeMap<String, Value>, found: Vec<Value>) -> Result<()> {
    for row in found {
        let id = row["id"]
            .as_str()
            .ok_or_else(|| Error::Invalid("missing PR id".into()))?;
        rows.insert(id.into(), row);
    }
    Ok(())
}
fn departures(
    poll: &mut Poll,
    rows: &mut BTreeMap<String, Value>,
    old: &State,
) -> Result<BTreeMap<String, String>> {
    poll.limit_departures();
    let mut missing = old
        .active
        .keys()
        .filter_map(|k| k.strip_prefix("id:"))
        .filter(|id| !rows.contains_key(*id));
    let mut departed = vec![];
    for id in missing.by_ref().take(10) {
        let row = poll.departed(id)?;
        if row["state"] != "OPEN" {
            departed.push(row);
        }
    }
    let deferred = missing
        .map(|id| (format!("id:{id}"), String::new()))
        .collect();
    for_page(rows, departed)?;
    Ok(deferred)
}
fn step(old: &State, s: &Snapshot, _now: i64) -> Result<(State, Vec<Alert>)> {
    let mut state = State {
        seq: old.seq,
        active: s.local.clone(),
        ..State::default()
    };
    let mut alerts = Vec::new();
    for (id, row) in &s.rows {
        let facts = conditions::facts(row, s.mode, &s.bot)?;
        if row["state"] == "OPEN" {
            state.active.insert(format!("id:{id}"), String::new());
        }
        for_pr(old, s, &mut state, &mut alerts, row, facts);
    }
    if s.mode == Mode::Audit {
        audit::changes(old, &state, &mut alerts);
    }
    state.since.insert("baseline".into(), 1);
    Ok((state, alerts))
}
fn for_pr(
    old: &State,
    s: &Snapshot,
    next: &mut State,
    events: &mut Vec<Alert>,
    row: &Value,
    facts: Vec<(String, String)>,
) {
    let repo = row["repository"]["nameWithOwner"]
        .as_str()
        .unwrap_or_default();
    let key = format!("{repo}#{}", row["number"]);
    let owner = s.scope.owners.get(&key.to_lowercase());
    for (kind, detail) in facts {
        let identity = format!("{key}:{kind}");
        let line = if s.mode == Mode::Prs {
            detail
        } else {
            format!("{kind} {key} {detail}")
        };
        if s.mode == Mode::Audit {
            next.active.insert(identity, line);
            continue;
        }
        let mut alert = Alert::start(&line);
        if s.mode == Mode::Pulls {
            alert.owner = owner.cloned();
            let target = owner.map_or("?", String::as_str);
            alert.text = alert
                .text
                .replacen(&key, &format!("{key} owner={target}"), 1);
        }
        let changed = old.active.get(&identity) != Some(&alert.text);
        next.active.insert(identity, alert.text.clone());
        if changed && (s.mode == Mode::Prs || old.since.contains_key("baseline")) {
            events.push(alert);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reviewer_tracks_threads_and_rejects_partial_pages() {
        let node = json!({"id":"id","repository":{"nameWithOwner":"a/b"},"number":7,"title":"change","url":"url","state":"OPEN","headRefOid":"abc",
 "commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS"}}}]},
 "latestReviews":{"pageInfo":{"hasNextPage":false},"nodes":[]},
 "reviewThreads":{"pageInfo":{"hasNextPage":false},"nodes":[{"id":"t","isResolved":false}]}});
        let mut snap = Snapshot {
            mode: Mode::Prs,
            scope: Scope {
                queries: vec![],
                owners: BTreeMap::new(),
                clones: vec![],
            },
            rows: BTreeMap::from([("id".into(), node)]),
            bot: String::new(),
            local: BTreeMap::new(),
        };
        let (old, a) = step(&State::default(), &snap, 0).unwrap();
        assert_eq!(a[0].text, "change (url): unresolved thread t");
        assert_eq!(step(&old, &snap, 1).unwrap().1, Vec::new());
        snap.rows.get_mut("id").unwrap()["reviewThreads"]["pageInfo"]["hasNextPage"] = true.into();
        assert!(step(&old, &snap, 2).is_err());
    }
}
