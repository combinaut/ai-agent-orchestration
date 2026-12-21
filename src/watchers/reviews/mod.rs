mod audit;
mod authored;
mod conditions;
mod reviewer;
use super::{
    Alert, Error, Mode, Paths, Result, State, Store, values,
    watch::pulls::{self, Poll, Scope},
};
use crate::external::github;
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn scan(mode: Mode, db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    if mode == Mode::Audit {
        return audit::scan(db, old, paths, now);
    }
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
    let local = departures(&mut poll, &mut rows, old, mode)?;
    if mode != Mode::Prs {
        poll.gates(&mut rows, &scope.clones);
    }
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
    mode: Mode,
) -> Result<BTreeMap<String, String>> {
    if mode == Mode::Pulls {
        poll.limit_departures();
    }
    let mut missing = old
        .active
        .keys()
        .filter_map(|k| k.strip_prefix("id:"))
        .filter(|id| !rows.contains_key(*id));
    let mut departed = vec![];
    for id in missing
        .by_ref()
        .take(if mode == Mode::Prs { 1000 } else { 10 })
    {
        let row = poll.departed(id)?;
        departed.push(row);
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
        before: old.before.clone(),
        ..State::default()
    };
    let mut alerts = Vec::new();
    for (id, row) in &s.rows {
        let facts = conditions::facts(row, s.mode, &s.bot)?;
        if row["state"] == "OPEN" {
            state.active.insert(format!("id:{id}"), String::new());
        }
        match s.mode {
            Mode::Prs => reviewer::observe(&mut state, &mut alerts, row, facts),
            Mode::Pulls => authored::observe(
                s,
                &mut state,
                &mut alerts,
                row,
                facts,
                old.since.contains_key("baseline"),
            ),
            _ => return Err(Error::Invalid("unexpected review mode".into())),
        }
    }
    if s.mode == Mode::Pulls {
        authored::finish(&mut state, old, &mut alerts);
    }
    state.since.insert("baseline".into(), 1);
    Ok((state, alerts))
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
#[cfg(test)]
mod transitions;
