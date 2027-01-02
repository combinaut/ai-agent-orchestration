mod corrections;
mod links;
mod panel;
mod questions;
pub(super) mod review;
mod status;
pub(super) mod submissions;
use super::{Alert, Mode, Paths, Result, State, Store, values, watch};
pub(super) use status::{Status, paused};
use std::{collections::BTreeMap, path::Path};

pub(super) fn scan(db: &mut Store, old: &State, paths: &Paths, now: i64) -> Result<()> {
    let cfg = values()?;
    let base = paths.claude.root().join("coordinator");
    let files = panel::Files::resolve(paths, &base, &cfg);
    let herdr = crate::external::agents::herdr_binary(|| cfg.get("ORCH_HERDR_BIN").cloned());
    let snapshot = questions::with_live(&files.status, &herdr)?;
    let statuses = &snapshot.statuses;
    let data = panel::load(&files.state)?;
    let (mut new, mut alerts) = step(old, statuses, now);
    let labels = crate::external::todo::Labels::from_agents(snapshot.agents.as_deref());
    let presence = panel::observe(&data, &mut new, &labels, now)?;
    panel::restore(&data, &mut new);
    alerts.extend(links::refresh(old, &mut new, now, &data, statuses));
    if !db.preview {
        let names = submissions::recipients(&base);
        let _guard = watch::lock(&files.questions, ".answers")?;
        alerts.extend(submissions::collect(
            &base,
            old,
            &mut new,
            &files.state,
            &snapshot,
            &names,
            now,
        )?);
        added(old, &mut new, &mut alerts);
        let mut checks = panel::save(&files, &new, statuses, now, &labels, &presence)?;
        checks.extend(snapshot.corrections.alerts(&base, &labels, old, &mut new));
        let mut delivery = alerts.clone();
        delivery.extend(checks);
        db.save_with_delivery(Mode::Todo, new.clone(), &alerts, &delivery, now)?;
        return submissions::prune(&base, &new, now);
    }
    added(old, &mut new, &mut alerts);
    db.save(Mode::Todo, new, &alerts, now)
}
pub(super) fn collect(dir: &Path) -> Result<BTreeMap<String, Status>> {
    read_statuses(dir, &mut corrections::Corrections::default())
}

fn read_statuses(
    dir: &Path,
    notes: &mut corrections::Corrections,
) -> Result<BTreeMap<String, Status>> {
    let mut map = BTreeMap::new();
    if !dir.is_dir() {
        map.insert(dir.display().to_string(), Status::Unreadable);
        return Ok(map);
    }
    for path in &watch::batch(dir, "md")? {
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let status =
            watch::read(path, 256 * 1024).map_or(Status::Unreadable, |s| notes.parse(name, &s));
        map.insert(name.into(), status);
    }
    Ok(map)
}
fn step(old: &State, rows: &BTreeMap<String, Status>, now: i64) -> (State, Vec<Alert>) {
    let mut next = State {
        seq: old.seq,
        ..State::default()
    };
    let mut alerts = vec![];
    for (name, status) in rows {
        if !matches!(status, Status::Unreadable) || old.since.contains_key(&format!("read:{name}"))
        {
            next.since.insert(format!("read:{name}"), now);
        }
        match status {
            Status::Unreadable => failed(old, &mut next, &mut alerts, name),
            Status::Parked => retain(old, &mut next, name),
            Status::Active(items) => add(&mut next, old, items, name, now),
        }
    }
    health(old, &mut next, rows, &mut alerts, now);
    (next, alerts)
}
fn health(
    old: &State,
    next: &mut State,
    rows: &BTreeMap<String, Status>,
    alerts: &mut Vec<Alert>,
    now: i64,
) {
    if rows
        .keys()
        .all(|k| Path::new(k).extension().is_some_and(|e| e == "md"))
    {
        next.since.insert("scanned".into(), now);
        for k in old
            .since
            .keys()
            .filter(|k| k.starts_with("failed:") && !next.since.contains_key(*k))
        {
            alerts.push(Alert::clear(&format!("TODO READ RECOVERED {}", &k[7..])));
        }
    } else {
        next.since.extend(
            old.since
                .iter()
                .filter(|(k, _)| {
                    k.starts_with("read:") || k.starts_with("failed:") || *k == "scanned"
                })
                .map(|(k, v)| (k.clone(), *v)),
        );
    }
}
fn added(old: &State, next: &mut State, alerts: &mut Vec<Alert>) {
    let new = next
        .active
        .iter()
        .filter(|(k, _)| {
            !baseline(old, k)
                && (!old.active.contains_key(*k)
                    || old.since.contains_key(&format!("deferred:{k}"))
                    || old.since.contains_key(&format!("closed:{k}")))
                && !next.since.contains_key(&format!("closed:{k}"))
                && !next.since.contains_key(&format!("hidden:{k}"))
                && !next.since.contains_key(&format!("pending:{k}"))
        })
        .collect::<Vec<_>>();
    if !old.since.contains_key("scanned") {
        return;
    }
    let mut visible = Vec::new();
    for (id, text) in new {
        if inactive(next, id) {
            next.since.insert(format!("deferred:{id}"), 1);
        } else {
            visible.push(text.as_str());
        }
    }
    if !visible.is_empty() {
        alerts.push(Alert::start(&format!(
            "TODO {} new: {}",
            visible.len(),
            visible.join("; ")
        )));
    }
}
fn inactive(state: &State, id: &str) -> bool {
    id.split_once('\0').is_some_and(|(source, text)| {
        !text.starts_with(crate::domain::todo::follow::PANE)
            && state.since.contains_key(&format!("inactive:{source}"))
    })
}
fn add(next: &mut State, old: &State, items: &[String], name: &str, now: i64) {
    for item in items {
        let key = format!("{name}\0{item}");
        next.since
            .insert(key.clone(), old.since.get(&key).copied().unwrap_or(now));
        next.active.insert(key, format!("{name}: {item}"));
    }
}
fn failed(old: &State, next: &mut State, alerts: &mut Vec<Alert>, name: &str) {
    let key = format!("failed:{name}");
    if !old.since.contains_key(&key) {
        alerts.push(Alert::start(&format!("TODO READFAIL {name}")));
    }
    next.since.insert(key, 1);
    retain(old, next, name);
}
fn retain(old: &State, next: &mut State, name: &str) {
    for (k, v) in &old.active {
        if Path::new(name).extension().is_some_and(|ext| ext == "md")
            && !k.starts_with(&format!("{name}\0"))
        {
            continue;
        }
        next.active.insert(k.clone(), v.clone());
        next.since.insert(k.clone(), old.since[k]);
    }
}

fn baseline(old: &State, id: &str) -> bool {
    let Some((name, _)) = id.split_once('\0') else {
        return false;
    };
    old.since.contains_key(&format!("failed:{name}"))
        && !old.since.contains_key(&format!("read:{name}"))
}
