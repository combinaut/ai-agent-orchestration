mod audit;
mod authored;
mod conditions;
mod departures;
mod failures;
mod reviewer;
use super::{
    Alert, Error, Mode, Paths, Result, State, Store, values,
    watch::pulls::{self, Poll, Scope},
};
use crate::external::github;
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn scan(mode: Mode, db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    if matches!(mode, Mode::Audit | Mode::Pulls) && values()?["ORCH_PR_AUTHOR"].is_empty() {
        return Ok(());
    }
    if mode == Mode::Audit {
        return audit::scan(db, old, paths, now);
    }
    let scope = std::env::var("ORCH_WATCHERS_PR_SCOPE").unwrap_or_default();
    let base = State {
        seq: old.seq,
        ..State::default()
    };
    let old = if mode == Mode::Prs
        && old
            .active
            .keys()
            .any(|k| k.starts_with("scope:") && k != &format!("scope:{scope}"))
    {
        &base
    } else {
        old
    };
    let snap = collect(mode, old, paths)?;
    let (mut state, alerts) = step(old, &snap, now)?;
    if mode == Mode::Prs {
        state.active.insert(format!("scope:{scope}"), String::new());
    }
    db.save(mode, state, &alerts, now)?;
    if mode == Mode::Prs {
        for a in alerts {
            println!("{}", a.text);
        }
    }
    Ok(())
}
fn collect(mode: Mode, old: &State, paths: &Paths) -> Result<Snapshot> {
    let end = github::now().after(580.);
    let cfg = values()?;
    let status = crate::external::status_file::directory(
        paths.claude.root(),
        &cfg["ORCH_USER_TODO_STATUS_DIR"],
    );
    let scope = if mode == Mode::Prs {
        pulls::reviewer()?
    } else {
        pulls::scope(&cfg, &status)?
    };
    let mut poll = Poll::new(&cfg, end)?;
    let mut snap = Snapshot {
        mode,
        scope,
        rows: BTreeMap::new(),
        bot: cfg["ORCH_BOT_REVIEWER_LOGIN"].clone(),
        local: BTreeMap::new(),
    };
    if let Some(error) = snap.scope.owner_error.take() {
        snap.local.insert("failed:owners".into(), error);
        snap.scope.owners =
            serde_json::from_value(old.before["owners"].clone()).unwrap_or_default();
    }
    failures::search(&mut poll, &mut snap)?;
    if !snap.local.keys().any(|k| k.starts_with("failed:github")) {
        departures::collect(&mut poll, &mut snap, old);
    }
    if mode == Mode::Pulls {
        poll.gates(&mut snap.rows, &snap.scope.clones);
    }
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
fn checkpoint(old: &State) -> State {
    State {
        seq: old.seq,
        before: old.before.clone(),
        ..State::default()
    }
}
fn step(old: &State, s: &Snapshot, now: i64) -> Result<(State, Vec<Alert>)> {
    let mut state = checkpoint(old);
    let mut alerts = Vec::new();
    let mut failed = s.local.clone();
    for (id, row) in &s.rows {
        let Some(facts) = failures::facts(s, row, &mut failed)? else {
            continue;
        };
        if s.mode == Mode::Prs && row["state"] == "OPEN" {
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
        departures::apply(s, &mut state, &mut alerts);
        authored::finish(&mut state, old, &mut alerts);
        state.before["captured_utc"] = now.into();
        state.before["owners"] = serde_json::to_value(&s.scope.owners)?;
        failures::report(&failed, &mut state, old, &mut alerts);
    }
    if s.mode == Mode::Prs {
        departures::retain(s, old, &mut state, &mut alerts, now);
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
                owner_error: None,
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
