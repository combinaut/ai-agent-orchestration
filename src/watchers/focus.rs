use super::{
    Paths, Result,
    todo::{self, Status},
    values,
    watch::{
        balance,
        roster::{self, Agent},
    },
};
use regex::RegexBuilder;
use std::collections::BTreeMap;

pub(super) fn scan(paths: &Paths) -> Result<()> {
    let cfg = values()?;
    let roster = roster::collect(&cfg)?;
    let base = paths.claude.root();
    let dir = match cfg["ORCH_USER_TODO_STATUS_DIR"].as_str() {
        "" => base.join("coordinator/status"),
        s => s.into(),
    };
    let status = todo::collect(&dir)?;
    let slots = match cfg["ORCH_HEAVY_SLOTS_DIR"].as_str() {
        "" => base.join("heavy-slots"),
        s => s.into(),
    };
    let count = balance::slots(&slots).map_or_else(|_| "?".to_owned(), |n| n.to_string());
    summary(&roster.rows, &status, &count)
}
fn summary(rows: &[Agent], status: &BTreeMap<String, Status>, count: &str) -> Result<()> {
    let pattern = std::env::var("ORCH_FOCUS_PATTERN").unwrap_or_default();
    let regex = RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .map_err(|e| super::Error::Invalid(e.to_string()))?;
    let focus = std::env::var("ORCH_FOCUS_ARCHITECT").unwrap_or_default();
    let mut groups = groups(rows, &regex, !pattern.is_empty());
    let workers = groups.values().map(|g| g.working).sum::<usize>();
    let live = groups.values().map(|g| g.focus).sum::<usize>();
    let mut idle = vec![];
    let mut missing = vec![];
    for row in rows.iter().filter(|r| r.role == "architect") {
        let Some((name, waiting)) = architect(row, status) else {
            continue;
        };
        let group = groups.entry(row.workspace.clone()).or_default();
        let busy = group.working > 0 || row.status == "working";
        if !busy && !waiting && group.running == 0 {
            continue;
        }
        if !busy {
            idle.push(name);
        }
        if !pattern.is_empty() && group.focus == 0 && name != focus {
            missing.push(name);
        }
    }
    println!(
        "FOCUS workers={workers} focus_workers_live={live} slots={count} idle_no_worker={} no_focus_worker={}",
        list(&idle),
        list(&missing)
    );
    Ok(())
}
#[derive(Default)]
struct Group {
    running: usize,
    working: usize,
    focus: usize,
}
fn architect<'a>(r: &'a Agent, states: &BTreeMap<String, Status>) -> Option<(&'a str, bool)> {
    let name = r.name.strip_prefix("Architect::")?;
    let state = states.get(&format!("{name}.md"));
    if matches!(state, Some(Status::Parked)) {
        return None;
    }
    Some((
        name,
        matches!(state,Some(Status::Active(items)) if !items.is_empty()),
    ))
}
fn list(items: &[&str]) -> String {
    if items.is_empty() {
        "none".into()
    } else {
        items.join(",")
    }
}

fn groups(rows: &[Agent], regex: &regex::Regex, enabled: bool) -> BTreeMap<String, Group> {
    let mut groups = BTreeMap::<String, Group>::new();
    for row in rows.iter().filter(|r| !r.leader()) {
        let Some(owner) = &row.owner else { continue };
        let group = groups.entry(owner.clone()).or_default();
        group.running += 1;
        group.working += usize::from(row.status == "working");
        group.focus += usize::from(enabled && regex.is_match(&row.name));
    }

    groups
}
