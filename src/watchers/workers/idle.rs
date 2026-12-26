use super::{Agent, Alert, Snapshot, State};

pub(super) fn observe(
    r: &Agent,
    s: &Snapshot,
    old: &State,
    next: &mut State,
    events: &mut Vec<Alert>,
    now: i64,
) {
    let leader = r.role == "architect";
    if leader && s.paused.contains(&r.pane) {
        return;
    }
    let resumed = super::signals::resumed(r, &s.signals, old, next);
    let id = r.key();
    let key = format!(
        "wait:{id}:{}:{}",
        r.owner.as_deref().unwrap_or_default(),
        r.seq
    );
    if !leader && (!s.roster.owners_known || next.active.contains_key(&format!("bad:{}", r.pane))) {
        retain(&format!("wait:{id}:"), old, next);
        return;
    }
    if !matches!(r.status.as_str(), "done" | "idle") {
        return;
    }
    if !leader
        && (r.leader() || r.owner.is_none() || (!resumed && s.signals.suppressed.contains(&r.pane)))
    {
        return;
    }
    if next.active.contains_key(&format!("review:{id}")) {
        return;
    }
    waiting(r, s, old, next, events, now, key);
}
fn waiting(
    r: &Agent,
    s: &Snapshot,
    old: &State,
    next: &mut State,
    events: &mut Vec<Alert>,
    now: i64,
    key: String,
) {
    let leader = r.role == "architect";
    let start = old.since.get(&key).copied().unwrap_or(now);
    next.since.insert(key.clone(), start);
    let elapsed = now - start;
    let sent = format!("sent:{key}");
    if let Some(t) = old.since.get(&sent) {
        next.since.insert(sent.clone(), *t);
    }
    let Some(line) = line(
        r,
        s,
        elapsed,
        leader,
        old.active.get(&key).map(|p| stage(p)),
        now - old.since.get(&sent).copied().unwrap_or(now),
    ) else {
        return;
    };
    let prior = old.active.get(&key);
    if prior.is_none_or(|p| stage(p) != stage(&line)) {
        next.since.insert(sent, now);
        events.push(Alert::start(&line));
    }
    next.active.insert(key, line);
}
fn retain(prefix: &str, old: &State, next: &mut State) {
    for (key, start) in old.since.iter().filter(|(k, _)| k.starts_with(prefix)) {
        next.since.insert(key.clone(), *start);
        let sent = format!("sent:{key}");
        if let Some(t) = old.since.get(&sent) {
            next.since.insert(sent, *t);
        }
        if let Some(line) = old.active.get(key) {
            next.active.insert(key.clone(), line.clone());
        }
    }
}
pub(super) fn stage(s: &str) -> u8 {
    if s.contains(" ESCALATE ") {
        2
    } else {
        u8::from(s.contains(" REPEAT "))
    }
}
fn line(
    r: &Agent,
    s: &Snapshot,
    elapsed: i64,
    leader: bool,
    previous: Option<u8>,
    since: i64,
) -> Option<String> {
    let name = &r.name;
    let pane = &r.pane;
    let minutes = elapsed / 60;
    if leader {
        return (elapsed >= s.cfg["ORCH_ARCHITECT_IDLE_S"].parse().ok()?)
            .then(|| format!("ARCHITECT IDLE {pane} {name} {minutes}m"));
    }
    let wait = s.cfg["ORCH_WAIT_S"].parse::<f64>().ok()?;
    let gap = s.cfg["ORCH_WAIT_REPEAT_S"].parse::<f64>().ok()?.max(60.);
    let seconds = f64::from(i32::try_from(elapsed).ok()?);
    if seconds <= wait {
        return None;
    }
    let advance = f64::from(i32::try_from(since).ok()?) >= gap;
    let stage = previous.map_or(0, |n| n + u8::from(advance));
    let suffix = if stage >= 2 {
        " ESCALATE"
    } else if stage == 1 {
        " REPEAT"
    } else {
        ""
    };
    let owner = r.owner.as_ref()?;
    let tail = format!(
        " pane={pane} owner={owner} {minutes}m session={}{suffix} (may be waiting on its own job)",
        r.key()
    );
    Some(message(name, &tail))
}
fn message(name: &str, tail: &str) -> String {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = if name.is_empty() { "worker" } else { &name };
    let budget = 145usize.saturating_sub(tail.chars().count()).clamp(1, 24);
    let name = name.chars().take(budget).collect::<String>();
    format!("WORKER WAITING {name}{tail}")
}
pub(super) fn clear(old: &State, key: &str, value: &str, now: i64) -> Option<Alert> {
    let (name, rest) = value
        .strip_prefix("WORKER WAITING ")?
        .rsplit_once(" pane=")?;
    let (fields, session) = rest.split_once(" session=")?;
    let fields = fields.rsplit_once(' ')?.0;
    let session = session.split_whitespace().next()?;
    let minutes = (now - old.since.get(key)?) / 60;
    let tail = format!(
        " pane={fields} {minutes}m session={session} cleared (may be waiting on its own job)"
    );
    Some(Alert::clear(&message(name, &tail)))
}

pub(super) fn paused(
    paths: &super::Paths,
    cfg: &super::Values,
    roster: &super::Roster,
) -> super::BTreeSet<String> {
    use crate::external::status_file;
    let dir = status_file::directory(paths.claude.root(), &cfg["ORCH_USER_TODO_STATUS_DIR"]);
    let mut paused = super::BTreeSet::new();
    for row in roster.rows.iter().filter(|r| r.role == "architect") {
        let name = row.name.strip_prefix("Architect::").unwrap_or(&row.name);
        let files = status_file::filename(&row.workspace)
            .into_iter()
            .chain([format!("Architect::{name}.md"), format!("{name}.md")]);
        let status = files
            .filter(|file| !file.contains('/'))
            .find_map(|file| super::watch::read(&dir.join(file), 256 * 1024).ok());
        if status.as_deref().is_some_and(crate::watchers::todo::paused) {
            paused.insert(row.pane.clone());
        }
    }
    paused
}
