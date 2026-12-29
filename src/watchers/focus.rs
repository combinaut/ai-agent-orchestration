mod prs;
use super::{
    Error, Paths, Result,
    todo::{self, Status},
    values,
    watch::{self, balance},
};
use crate::{
    domain::open_work::{self, Work},
    external::{agents, open_work::Local},
};
mod settings;
use crate::domain::agents::name_format::NameFormat;
use settings::settings;
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};
pub(super) fn scan(paths: &Paths) -> Result<()> {
    let cfg = values()?;
    let end = Instant::now() + Duration::from_secs(25);
    let client = agents::Client::new(&cfg, Some(end));
    let work = open_work::load(&client, &Local(end));
    let dir = crate::external::status_file::directory(
        paths.claude.root(),
        &cfg["ORCH_USER_TODO_STATUS_DIR"],
    );
    let slots = super::slot_dir(paths, &cfg);
    let format = client.format;
    let result = work
        .map_err(|e| Error::Invalid(format!("open work: {e}")))
        .and_then(|work| summary(&work, &dir, &slots, &format));
    match result {
        Ok(line) => println!("{line}"),
        Err(e) => println!("FOCUS READFAIL {e}"),
    }
    Ok(())
}
#[derive(Default)]
struct Group {
    running: usize,
    working: usize,
    focus: usize,
    pattern: Option<regex::Regex>,
    except: String,
}
fn groups(work: &Work) -> Result<BTreeMap<String, Group>> {
    let mut groups = BTreeMap::<String, Group>::new();
    for p in work
        .panes
        .iter()
        .filter(|p| p.role.as_deref() == Some("architect"))
    {
        let Some(id) = &p.workspace else { continue };
        let (pattern, except) = settings(p.cwd.as_deref())
            .map_err(|e| Error::Invalid(format!("ORCH_FOCUS_PATTERN {e}")))?;
        groups.insert(
            id.clone(),
            Group {
                pattern,
                except,
                ..Group::default()
            },
        );
    }
    count(work, &mut groups);
    Ok(groups)
}
fn count(work: &Work, groups: &mut BTreeMap<String, Group>) {
    for p in work.panes.iter().filter(|p| {
        !p.agent.is_null() && !matches!(p.role.as_deref(), Some("architect" | "coordinator"))
    }) {
        let Some(w) = work
            .workspaces
            .iter()
            .find(|w| Some(&w.id) == p.workspace.as_ref())
        else {
            continue;
        };
        let Some(owner) = &w.owner else { continue };
        let group = groups.entry(owner.clone()).or_default();
        group.running += 1;
        group.working += usize::from(p.status == "working");
        group.focus += usize::from(group.pattern.as_ref().is_some_and(|r| r.is_match(&w.label)));
    }
}
fn summary(work: &Work, dir: &Path, slots: &Path, format: &NameFormat) -> Result<String> {
    let groups = groups(work)?;
    let workers = groups.values().map(|g| g.working).sum::<usize>();
    let live = groups.values().map(|g| g.focus).sum::<usize>();
    let statuses = read_status(dir)?;
    let slots = balance::live(slots);
    let count = slots
        .as_ref()
        .map_or_else(|_| "?".into(), |s| s.len().to_string());
    let (idle, missing) = architects(
        work,
        dir,
        &statuses,
        &groups,
        slots.as_deref().unwrap_or_default(),
        format,
    )?;
    let list = |v: Vec<String>| {
        if v.is_empty() {
            "none".into()
        } else {
            v.join(",")
        }
    };
    Ok(format!(
        "FOCUS workers={workers} focus_workers_live={live} slots={count} idle_no_worker={} no_focus_worker={}",
        list(idle),
        list(missing)
    ))
}
fn waiting(
    dir: &Path,
    records: &BTreeMap<String, Status>,
    id: &str,
    name: &str,
) -> Result<Option<bool>> {
    for file in super::status_files(id, name) {
        let Some(status) = records.get(&file) else {
            continue;
        };
        let text = watch::read(&dir.join(&file), 256 * 1024)?;
        if super::todo::paused(&text) {
            return Ok(None);
        }
        return Ok(Some(
            matches!(status,Status::Active(items) if !items.is_empty()),
        ));
    }
    Ok(Some(false))
}
fn architects(
    work: &Work,
    dir: &Path,
    statuses: &BTreeMap<String, Status>,
    groups: &BTreeMap<String, Group>,
    slots: &[String],
    format: &NameFormat,
) -> Result<(Vec<String>, Vec<String>)> {
    let mut pulls = prs::Pulls::new();
    let default = *format == NameFormat::default();
    let (mut idle, mut missing) = (Vec::new(), Vec::new());
    for p in work
        .panes
        .iter()
        .filter(|p| p.role.as_deref() == Some("architect"))
    {
        let Some(id) = &p.workspace else { continue };
        let Some(name) = (if default {
            NameFormat::legacy_body(&p.title).map(str::to_owned)
        } else {
            format.read(&p.title).or_else(|| work.architect_area(id))
        }) else {
            continue;
        };
        let Some(wait) = waiting(dir, statuses, id, &name)? else {
            continue;
        };
        let g = &groups[id];
        let prefix = format!("{}-", name.to_lowercase().replace(':', ""));
        let busy =
            g.working > 0 || p.status == "working" || slots.iter().any(|v| v.starts_with(&prefix));
        if !busy && !wait && g.running == 0 && !pulls.open(work, id) {
            continue;
        }
        if !busy {
            idle.push(name.clone());
        }
        if g.pattern.is_some() && g.focus == 0 && name != g.except {
            missing.push(name);
        }
    }
    Ok((idle, missing))
}
fn read_status(dir: &Path) -> Result<BTreeMap<String, Status>> {
    let unavailable = || Error::Invalid(format!("status {}", dir.display()));
    let statuses = if dir.try_exists().map_err(|_| unavailable())? {
        todo::collect(dir).map_err(|_| unavailable())?
    } else {
        BTreeMap::new()
    };
    if let Some((file, _)) = statuses
        .iter()
        .find(|(_, s)| matches!(s, Status::Unreadable))
    {
        return Err(Error::Invalid(format!(
            "status {}",
            dir.join(file).display()
        )));
    }
    Ok(statuses)
}
