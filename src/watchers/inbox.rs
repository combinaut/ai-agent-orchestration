use super::{Error, Paths, Result, Store, watch};
use regex::RegexSet;
use std::io::Write;

fn patterns() -> Result<RegexSet> {
    RegexSet::new(include_str!("feed-actions.regex").lines())
        .map_err(|e| Error::Invalid(e.to_string()))
}
pub(super) fn follow(db: &Store) -> Result<()> {
    let actions = patterns()?;
    db.follow(|line| {
        if actions.is_match(line) {
            writeln!(std::io::stdout(), "{}", redact(line))?;
        }
        Ok(())
    })
}
fn redact(line: &str) -> String {
    let Some((head, _)) = line.split_once(" owner=") else {
        return line.into();
    };
    if !head.contains("pulls: ") {
        return line.into();
    }
    let reason = line.split_whitespace().next_back().unwrap_or_default();
    format!("{head} {reason}; read the PR on GitHub")
}
fn fyi(mode: &str, a: &super::Alert) -> bool {
    let text = &a.text;
    a.reason == "digest"
        || (mode == "audit"
            && [
                "RED ",
                "THREADS ",
                "COPILOT ",
                "COMMENTED ",
                "CHANGES ",
                "APPROVED",
            ]
            .iter()
            .any(|p| text.starts_with(p)))
        || (a.reason == "clear" && !text.contains("READFAIL") && !text.contains("read failed"))
        || (text.starts_with("WORKER WAITING ") && !text.contains(" ESCALATE"))
        || [
            "BALANCE READFAIL",
            "SLOT WAIT ",
            "SLOT FAIL ",
            "TODO AUTO-CLOSED ",
        ]
        .iter()
        .any(|p| text.starts_with(p))
}
pub(super) fn scan(db: &mut Store, paths: &Paths, now: i64) -> Result<()> {
    let cfg = super::values()?;
    db.sync_cursor(now, !cfg["ORCH_PR_AUTHOR"].is_empty())?;
    db.bindings(paths, &cfg, now)?;
    db.release(&cfg, now)?;
    db.stale(now)?;
    deliver(db, paths, now)?;
    watch::atomic(&db.dir.join("inbox.heartbeat"), b"")
}
fn deliver(db: &Store, paths: &Paths, now: i64) -> Result<()> {
    let marker = db.dir.join("coordinator-unbound");
    if marker.try_exists()?
        && paths
            .claude
            .root()
            .join("coordinator/watchers/bindings/coordinator.json")
            .try_exists()?
    {
        std::fs::remove_file(marker)?;
    }
    let actions = patterns()?;
    let mut waking = false;
    for item in db.ready(now)? {
        if item.alert.reason == "wake" && std::mem::replace(&mut waking, true) {
            continue;
        }
        dispatch(db, paths, now, &actions, &item)?;
    }
    Ok(())
}
fn dispatch(
    db: &Store,
    paths: &Paths,
    now: i64,
    actions: &RegexSet,
    item: &watch::Pending,
) -> Result<()> {
    let a = &item.alert;
    if a.reason == "wake" {
        return wake(db, paths, item, now);
    }
    let line = a.line(&item.mode, item.at);
    let action = actions.is_match(&line);
    let direct = a.owner.is_some()
        || (a.reason == "start"
            && a.text.starts_with("WORKER WAITING ")
            && a.text.contains(" ESCALATE "));
    if item.mode == "todo" && (a.text.starts_with("TODO ANSWER ") || a.text == "TODO CHECK") {
        return panel(db, paths, item, now);
    }
    if item.position.is_some() && !action && !direct && item.mode != "native" {
        return db.sent(item.id);
    }
    if item.position.is_none() && item.mode != "native" {
        let pos = db.post(&line, fyi(&item.mode, a))?;
        if !direct && !action {
            return db.sent(item.id);
        }
        db.written(item, pos, if direct { now } else { now + 20 }, action)?;
        if !direct {
            return Ok(());
        }
    }
    if !direct && item.position.is_some_and(|pos| db.acknowledged(pos)) {
        return db.sent(item.id);
    }
    if !db.retry(item.id, now)? {
        return Ok(());
    }
    send(db, item, paths, &line)
}
fn send(db: &Store, item: &watch::Pending, paths: &Paths, line: &str) -> Result<()> {
    let message = message(item, line);
    if let Err(e) = watch::send(paths, &item.alert, &message) {
        report_delivery(db, item.id, &e)?;
        return Ok(());
    }
    db.sent(item.id)
}
fn report_delivery(db: &Store, id: i64, error: &Error) -> Result<()> {
    if !matches!(error, Error::UnboundCoordinator) {
        eprintln!("delivery {id}: {error}");
        return Ok(());
    }
    match std::fs::File::create_new(db.dir.join("coordinator-unbound")) {
        Ok(_) => eprintln!("{error}"),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
fn message(item: &watch::Pending, line: &str) -> String {
    if item.mode == "native" {
        return format!("{} [alert {}]", item.alert.text, item.id);
    }
    if item.mode == "answers" && item.alert.text.starts_with("ANSWER ") {
        return format!(
            "answers: {}. No reply needed. [alert {}]",
            item.alert.text, item.id
        );
    }
    let body = if item.alert.owner.is_some() {
        line.split_once(' ').map_or(line, |(_, v)| v)
    } else {
        line
    };
    let question = body.starts_with("workers: WORKER QUESTION ");
    let id = body.split_whitespace().find_map(|s| s.strip_prefix("id="));
    let suffix = id.filter(|_| question).map_or_else(
        || "No reply needed.".into(),
        |id| format!("Answer with orch-signal answer {id} <text>."),
    );
    format!("{}. {suffix} [alert {}]", redact(body), item.id)
}
fn wake(db: &Store, paths: &Paths, item: &watch::Pending, now: i64) -> Result<()> {
    if !db.retry(item.id, now)? {
        return Ok(());
    }
    match watch::wake::resume(paths, &item.alert.text, item.id, now) {
        Ok(true) => db.sent(item.id),
        Ok(false) => Ok(()),
        Err(err) => {
            eprintln!("wake {}: {err}", item.id);
            Ok(())
        }
    }
}
fn panel(db: &Store, paths: &Paths, item: &watch::Pending, now: i64) -> Result<()> {
    if item.alert.text == "TODO CHECK" {
        return super::todo::review::deliver(db, paths, item, now);
    }
    if !db.retry(item.id, now)? {
        return Ok(());
    }
    let message = format!(
        "todo: {}. No reply needed. [alert {}]",
        item.alert.text, item.id
    );
    match super::todo::submissions::deliver(paths, &item.alert, &message, now) {
        Ok(true) => db.sent(item.id),
        Ok(false) => Ok(()),
        Err(e) => {
            report_delivery(db, item.id, &e)?;
            Ok(())
        }
    }
}
