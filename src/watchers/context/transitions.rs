use super::{Agent, Alert, Snapshot, State, Value, amount, leader, worker};

pub(super) fn step(old: &State, s: &Snapshot<'_>, _now: i64) -> (State, Vec<Alert>) {
    let mut state = State {
        seq: old.seq,
        ..State::default()
    };
    let mut starts = vec![];
    for (row, v) in &s.rows {
        observe(old, s, row, v, &mut state, &mut starts);
    }
    let mut alerts = old
        .active
        .iter()
        .filter(|(key, line)| {
            !key.starts_with("window-warning:")
                && state
                    .active
                    .get(*key)
                    .is_none_or(|next| subject(next) != subject(line))
        })
        .map(|(_, line)| Alert::clear(&subject(line)))
        .collect::<Vec<_>>();
    let count = old.since.get("workspace").copied().unwrap_or_default();
    if !s.known {
        state.since.insert("workspace".into(), count + 1);
        if count == 2 {
            alerts.push(Alert::start("context read failed 3 times (WorkspaceList)"));
        }
    } else if count >= 3 {
        alerts.push(Alert::clear("context READ RECOVERED"));
    }
    alerts.extend(starts);
    (state, alerts)
}
fn observe(
    old: &State,
    s: &Snapshot<'_>,
    r: &Agent,
    v: &Value,
    state: &mut State,
    starts: &mut Vec<Alert>,
) {
    let key = r.key();
    let prior = old.active.get(key);
    let latched = latch(prior, s.known, r).filter(|line| still_due(old, s, r, v, line));
    state.before[key] = old.before[key].clone();
    let next = if r.leader() {
        leader(r, v, &s.cfg)
    } else if s.known {
        worker(r, v, s)
    } else {
        None
    };
    let text = next.as_ref().map_or("", |(_, a)| a.text.as_str());
    warning(old, s, r, v, state);
    if let Some(previous) = latched
        && (text.is_empty()
            || (previous.starts_with("RECYCLE-WORKER-HARD ")
                && text.starts_with("RECYCLE-WORKER-SOFT ")))
    {
        state.active.insert(key.into(), previous.clone());
        return;
    }
    if r.leader()
        && text.starts_with("NOSENSOR ")
        && prior.is_some_and(|p| p.starts_with("RECYCLE "))
    {
        state.active.insert(key.into(), old.active[key].clone());
    }
    if let Some((_, a)) = next {
        if !text_is_missing(&a) {
            state.before[key] = v.clone();
        }
        record(old, key, state, starts, a);
    }
}
fn latch<'a>(prior: Option<&'a String>, known: bool, r: &Agent) -> Option<&'a String> {
    let owner = r.owner.as_deref().unwrap_or_default();
    prior.filter(|line| {
        line.starts_with("RECYCLE-WORKER-")
            && (!known
                || (!owner.is_empty()
                    && line.split_whitespace().nth(2) == Some(&format!("owner={owner}"))))
    })
}
fn record(old: &State, key: &str, state: &mut State, starts: &mut Vec<Alert>, a: Alert) {
    let name = if a.text.starts_with("NOSENSOR ") {
        format!("nosensor:{key}")
    } else {
        key.into()
    };
    state.active.insert(name.clone(), a.text.clone());
    if old
        .active
        .get(&name)
        .is_none_or(|line| subject(line) != subject(&a.text) || escalated(line, &a.text))
    {
        starts.push(a);
    }
}
fn subject(line: &str) -> String {
    if let Some(rest) = line.strip_prefix("NOSENSOR ") {
        return format!(
            "NOSENSOR CLEARED {}",
            rest.split_whitespace().next().unwrap_or_default()
        );
    }
    let label = line.rsplit_once(' ').map_or(line, |(s, _)| s);
    format!("{label} cleared")
}
fn escalated(old: &str, new: &str) -> bool {
    let value = |line: &str| {
        line.split_whitespace()
            .next_back()?
            .trim_end_matches(['k', '%'])
            .parse::<f64>()
            .ok()
    };
    new.starts_with("RECYCLE ")
        && value(old)
            .zip(value(new))
            .is_some_and(|(a, b)| b >= a * 1.5)
}
fn warning(old: &State, s: &Snapshot<'_>, r: &Agent, v: &Value, state: &mut State) {
    let key = format!("window-warning:{}", r.key());
    if old.active.contains_key(&key) {
        state.active.insert(key, "logged".into());
        return;
    }
    if r.owner.is_none()
        || r.leader()
        || amount(v).is_none()
        || v["window"].as_u64().is_some_and(|x| x > 0)
    {
        return;
    }
    eprintln!(
        "context: {} model window unavailable; using configured worker hard limit {} tokens (no clamp)",
        r.pane, s.cfg["ORCH_WORKER_HARD_TOKENS"]
    );
    state.active.insert(key, "logged".into());
}

fn text_is_missing(a: &Alert) -> bool {
    a.text.starts_with("NOSENSOR ")
}
fn still_due(old: &State, s: &Snapshot<'_>, r: &Agent, v: &Value, line: &str) -> bool {
    let mut reading = old.before[r.key()].clone();
    if !s.known || reading.is_null() {
        return true;
    }
    if v["window"].as_u64().is_some_and(|w| w > 0) {
        reading["window"] = v["window"].clone();
    }
    let stage = super::stage(&s.policy, &reading, &s.cache);
    if line.starts_with("RECYCLE-WORKER-HARD ") {
        stage == Some("HARD")
    } else {
        stage.is_some()
    }
}
