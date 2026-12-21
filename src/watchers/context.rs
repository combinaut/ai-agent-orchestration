use super::{
    Alert, Mode, Paths, Result, State, Store, values,
    watch::{
        roster::{self, Agent},
        sensors::Sensors,
    },
};
use crate::domain::{
    agents::recycle::{Policy, stage},
    settings::Values,
};
use serde_json::Value;
pub(super) fn scan(db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    let cfg = values()?;
    let roster = roster::collect(&cfg)?;
    let sensors = Sensors::new(paths);
    let policy = Policy::try_from(&cfg).map_err(|e| super::Error::Invalid(e.to_string()))?;
    let rows = roster
        .rows
        .iter()
        .filter(|r| matches!(r.provider.as_str(), "claude" | "codex"))
        .map(|r| (r, sensors.reading(r)))
        .collect();
    let snap = Snapshot {
        rows,
        known: roster.owners_known,
        cfg,
        policy,
        cache: sensors.cache,
    };
    let (state, alerts) = step(old, &snap, now);
    db.save(Mode::Context, state, &alerts, now)
}
struct Snapshot<'a> {
    rows: Vec<(&'a Agent, Value)>,
    known: bool,
    cfg: Values,
    policy: Policy,
    cache: Value,
}
fn step(old: &State, s: &Snapshot<'_>, _now: i64) -> (State, Vec<Alert>) {
    let mut state = State {
        seq: old.seq,
        ..State::default()
    };
    let mut alerts = vec![];
    for (row, v) in &s.rows {
        let key = row.key();
        let prior = old.active.get(key);
        let next = if row.leader() {
            leader(row, v, &s.cfg)
        } else {
            worker(row, v, s, prior)
        };
        let Some((kind, alert)) = next else { continue };
        if prior != Some(&kind) {
            alerts.push(alert);
        }
        state.active.insert(key.into(), kind);
    }
    (state, alerts)
}
fn amount(v: &Value) -> Option<String> {
    if let Some(n) = v["tokens"].as_u64() {
        return Some(format!("{}k", n / 1000));
    }
    Some(format!("{:.0}%", 100. - v["remaining"].as_f64()?))
}
fn leader(r: &Agent, v: &Value, cfg: &Values) -> Option<(String, Alert)> {
    if r.provider != "claude" {
        return None;
    }
    let label = format!("{} {}", r.pane, r.name);
    let Some(used) = amount(v) else {
        return Some((
            "NOSENSOR".into(),
            Alert::start(&format!("NOSENSOR {label}")),
        ));
    };
    let due = if let Some(n) = v["tokens"].as_u64() {
        n >= cfg["ORCH_RECYCLE_TOKENS"].parse().ok()?
    } else {
        100. - v["remaining"].as_f64()? >= cfg["ORCH_RECYCLE_PCT"].parse().ok()?
    };
    due.then(|| {
        (
            "RECYCLE".into(),
            Alert::start(&format!("RECYCLE {label} {used}")),
        )
    })
}
fn worker(
    r: &Agent,
    v: &Value,
    s: &Snapshot<'_>,
    prior: Option<&String>,
) -> Option<(String, Alert)> {
    if !s.known {
        return Some((prior?.clone(), Alert::start("")));
    }
    let owner = r.owner.as_ref()?;
    let hard = format!("{owner}:HARD");
    if prior == Some(&hard) {
        return Some((hard, Alert::start("")));
    }
    let level = stage(&s.policy, v, &s.cache)?;
    let mut a = Alert::start(&format!(
        "RECYCLE-WORKER-{level} {} owner={owner} {} {}",
        r.pane,
        r.name,
        amount(v)?
    ));
    a.owner = Some(owner.clone());
    Some((format!("{owner}:{level}"), a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn hard_is_sticky_per_owner() {
        let mut row = Agent {
            owner: Some("w1".into()),
            session: "s".into(),
            pane: "w2:p1".into(),
            ..Agent::default()
        };
        let cfg = Values::from([
            ("ORCH_WORKER_SOFT_TOKENS", "300000".into()),
            ("ORCH_WORKER_HARD_TOKENS", "450000".into()),
            ("ORCH_RECYCLE_PCT", "55".into()),
            ("ORCH_WORKER_ASK_TIMEOUT_S", "600".into()),
        ]);
        let scan = |r: &Agent, old: &State, n: u32| {
            let s = Snapshot {
                rows: vec![(r, json!({"tokens":n,"window":500_000}))],
                known: true,
                cfg: cfg.clone(),
                policy: Policy::try_from(&cfg).unwrap(),
                cache: Value::Null,
            };
            step(old, &s, 1)
        };
        let (old, alerts) = scan(&row, &State::default(), 300_000);
        assert_eq!(alerts[0].text, "RECYCLE-WORKER-HARD w2:p1 owner=w1 300k");
        let (old, alerts) = scan(&row, &old, 10);
        assert_eq!(alerts, Vec::new());
        row.owner = Some("w3".into());
        assert_eq!(scan(&row, &old, 300_000).1[0].owner.as_deref(), Some("w3"));
    }
}
