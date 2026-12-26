mod branch;
mod cleanup;
mod first_run;
mod idle;
mod jobs;
mod signals;
mod snapshot;
use super::{
    Alert, Mode, Paths, Result, State, Store, values,
    watch::{
        self,
        roster::{self, Agent, Roster},
    },
};
use crate::domain::settings::Values;
use std::collections::BTreeSet;

struct Snapshot {
    checks: branch::Checks,
    cfg: Values,
    roster: Roster,
    closed: BTreeSet<String>,
    paused: BTreeSet<String>,
    signals: signals::Signals,
}
pub(super) fn scan(db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    let cfg = values()?;
    let mut roster = roster::collect(&cfg)?;
    snapshot::restore(&mut roster, old);
    let closed = watch::files(&db.dir.join("closed"))?
        .iter()
        .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
        .collect();
    let signals = signals::collect(paths, &roster, now)?;
    let snap = Snapshot {
        paused: idle::paused(paths, &cfg, &roster),
        checks: branch::collect(old, &roster, &cfg, now)?,
        cfg,
        roster,
        closed,
        signals,
    };
    let (mut state, mut alerts) = step(old, &snap, now);
    first_run::scan(&snap, old, &mut state, &mut alerts, now);
    jobs::filter(&snap, old, &mut state, &mut alerts)?;
    snapshot::capture(&snap, &mut state);
    if !db.preview {
        watch::subagents::check(paths, &snap.roster, &mut alerts, now);
    }
    db.save(Mode::Workers, state, &alerts, now)?;
    if !db.preview {
        cleanup::after_save(db, old, paths, &snap, now)?;
    }
    Ok(())
}
fn step(old: &State, s: &Snapshot, now: i64) -> (State, Vec<Alert>) {
    let mut state = State {
        seq: old.seq,
        ..State::default()
    };
    let mut alerts = vec![];
    for row in &s.roster.rows {
        snapshot::status(row, old, &mut state, &mut alerts, now);
        branch::observe(row, s, old, &mut state, &mut alerts, now);
        idle::observe(row, s, old, &mut state, &mut alerts, now);
    }
    if !s.roster.owners_known {
        signals::preserve(old, &mut state);
    }
    snapshot::failures(old, &state, &mut alerts);
    for (key, value) in &old.active {
        if state.active.contains_key(key) {
            continue;
        }
        if let Some(alert) = ended(key, value, s, old, now) {
            alerts.push(alert);
        }
    }
    for (key, owner, text) in &s.signals.events {
        if !old.active.contains_key(key) {
            let mut alert = Alert::start(text);
            alert.owner = Some(owner.clone());
            alerts.push(alert);
        }
        state.active.insert(key.clone(), String::new());
    }
    signals::wakes(old, &s.signals, &mut state, &mut alerts);
    (state, alerts)
}
fn ended(key: &str, value: &str, s: &Snapshot, old: &State, now: i64) -> Option<Alert> {
    if key.starts_with("wait:") {
        return idle::clear(old, key, value, now);
    }
    if key.starts_with("idle:") || key.starts_with("review:") {
        return Some(Alert::clear(&format!("{value} cleared")));
    }
    if !key.starts_with("pane:") {
        return None;
    }
    let (pane, status) = value.split_once(' ')?;
    if !matches!(status, "working" | "waiting" | "blocked" | "error")
        || s.roster.rows.iter().any(|r| r.pane == pane)
    {
        return None;
    }
    if s.closed.contains(pane) {
        return Some(Alert::clear(&format!("WORKER {pane} closed")));
    }
    Some(Alert::start(&format!("WORKER {pane} dead/disappeared")))
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn idle() -> Snapshot {
        let row = Agent {
            pane: "p1".into(),
            name: "task".into(),
            status: "idle".into(),
            owner: Some("w1".into()),
            ..Agent::default()
        };
        Snapshot {
            checks: branch::Checks::default(),
            cfg: Values::from([
                ("ORCH_WAIT_S", "600".into()),
                ("ORCH_WAIT_REPEAT_S", "1800".into()),
            ]),
            closed: BTreeSet::new(),
            paused: BTreeSet::new(),
            signals: signals::Signals::default(),
            roster: Roster {
                owners_known: true,
                rows: vec![row],
            },
        }
    }
    #[test]
    fn resumed_work_rearms_waiting() {
        let mut snap = idle();
        snap.signals.suppressed.insert("p1".into());
        snap.signals.done.push(("p1".into(), "job".into()));
        let (state, _) = step(&State::default(), &snap, 0);
        snap.roster.rows[0].status = "working".into();
        let (state, _) = step(&state, &snap, 10);
        snap.roster.rows[0].status = "done".into();
        let (state, _) = step(&state, &snap, 15);
        let (mut state, events) = step(&state, &snap, 616);
        snapshot::capture(&snap, &mut state);
        assert_eq!(state.before["waiting"]["p1"]["stage"], 1);
        assert_eq!(events.len(), 1);
    }
    #[test]
    fn idle_stages_and_disappearance() {
        let mut snapshot = idle();
        let (state, _) = step(&State::default(), &snapshot, 0);
        assert_eq!(step(&state, &snapshot, 600).1, Vec::new());
        let (state, events) = step(&state, &snapshot, 601);
        assert!(events[0].text.starts_with("WORKER WAITING task"));
        let (state, events) = step(&state, &snapshot, 2401);
        assert!(events[0].text.contains(" REPEAT "));
        let (state, events) = step(&state, &snapshot, 4201);
        assert!(events[0].text.contains(" ESCALATE "));
        snapshot.roster.rows[0].status = "working".into();
        let (state, events) = step(&state, &snapshot, 4300);
        assert_eq!(events[0].reason, "clear");
        snapshot.roster.rows.clear();
        assert_eq!(
            step(&state, &snapshot, 4400).1[0].text,
            "WORKER p1 dead/disappeared"
        );
    }
}

#[cfg(test)]
mod branch_tests {
    use super::*;
    #[test]
    fn idle_requires_confirmed_absence() {
        let mut s = super::tests::idle();
        let (old, _) = step(&State::default(), &s, 0);
        let fired = |s: &Snapshot| {
            step(&old, s, 7201)
                .1
                .into_iter()
                .any(|a| a.owner.as_deref() == Some("w1") && a.text == "WORKER IDLE p1 owner=w1")
        };
        assert!(!fired(&s));
        s.checks
            .insert("p1".into(), Some(watch::branch::Open::default()));
        assert!(fired(&s));
    }
}
