mod gates;
use super::reading::{Reading, bytes, heartbeat_at};
use crate::{
    domain::{
        remote::prs::{
            PrGate, PrItem, PrsSnapshot, PrsStatus, RawPr, parse_pr_key, project_one, snapshot,
            unavailable, unconfigured,
        },
        reviews::gate::Pr,
        settings::Values,
    },
    external::reviews::records,
    paths::Paths,
};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize)]
struct PullsFile {
    #[serde(default)]
    fails: u64,
    before: PullsBefore,
}

#[derive(Deserialize)]
struct PullsBefore {
    captured_utc: Option<u64>,
    prs: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    unreadable: Vec<String>,
}

#[derive(Deserialize)]
struct PullEntry {
    title: String,
    head: String,
    base: String,
    #[serde(default)]
    owner: Option<String>,
    lines: BTreeMap<String, String>,
    #[serde(default)]
    check_failures: Vec<String>,
}

fn pulls(path: &Path, stamp: u64, cached: bool) -> Option<PrsSnapshot> {
    let file: PullsFile = serde_json::from_slice(&bytes(path, 8 * 1024 * 1024).ok()?).ok()?;
    if cached && file.fails > 0 {
        return None;
    }
    let mut before = file.before;
    if before.prs.len() > 4096 || before.unreadable.len() > 4096 {
        return None;
    }
    let captured = before.captured_utc.or((file.fails == 0).then_some(stamp))?;
    let (total, owners_failed) = exclude_unreadable(&mut before)?;
    let items: Vec<_> = before
        .prs
        .into_iter()
        .filter_map(|(key, value)| item(&key, value))
        .collect();
    let dropped = total - items.len();
    let mut list = snapshot(items, captured);
    if file.fails > 0 {
        list.failures.push(("Pull request list", stamp));
    } else if owners_failed {
        list.failures.push(("Watcher owners", stamp));
    }
    list.unreadable = dropped;
    Some(list)
}

fn exclude_unreadable(before: &mut PullsBefore) -> Option<(usize, bool)> {
    let mut excluded = std::collections::BTreeSet::new();
    let mut owners_failed = false;
    for source in &before.unreadable {
        if source == "owners" {
            owners_failed = true;
            continue;
        }
        let key = source
            .strip_prefix("pr:")
            .or_else(|| source.strip_prefix("settings:"))?;
        before.prs.remove(key);
        excluded.insert(key);
    }
    Some((before.prs.len() + excluded.len(), owners_failed))
}

fn item(key: &str, value: serde_json::Value) -> Option<PrItem> {
    let entry: PullEntry = serde_json::from_value(value).ok()?;
    let pr = parse_pr_key(key)?;
    if pr.repo.len() > 256 || entry.base.is_empty() {
        return None;
    }
    project_one(&RawPr {
        repo: pr.repo,
        number: pr.number,
        title: entry.title,
        head: entry.head,
        base: entry.base,
        owner: entry.owner,
        kinds: entry.lines.into_keys().collect(),
        failures: entry.check_failures,
        gate: PrGate::default(),
    })
    .ok()
}

#[derive(Default)]
pub(crate) struct Readings {
    list: Reading<PrsSnapshot>,
    beat: Reading<u64>,
    gates: gates::Gates,
}

impl Readings {
    fn unconfigured(&self, path: &Path, values: &Values) -> bool {
        matches!(self.list, Reading::Initial)
            && matches!(path.try_exists(), Ok(false))
            && values
                .get("ORCH_PR_AUTHOR")
                .is_none_or(|s| s.trim().is_empty())
    }

    pub(crate) fn collect(&mut self, paths: &Paths, values: &Values, now: u64) -> PrsSnapshot {
        let dir = paths.orch.state("watchers");
        let path = dir.join("pulls.json");
        if self.unconfigured(&path, values) {
            return unconfigured(now);
        }
        let mut failures = Vec::new();
        let stamp = check_beat(&mut self.beat, &dir, now, &mut failures);
        let next = pulls(&path, stamp.unwrap_or(now), self.list.last().is_some());
        let list = self
            .list
            .update(next, "Pull request list", now, &mut failures);
        let Some(list) = list else {
            let mut snap = unavailable(failures[0].1);
            snap.failures = failures;
            return snap;
        };
        let mut snap = list.clone();
        failures.append(&mut snap.failures);
        if failures.is_empty() {
            self.gates
                .refresh(paths.claude.home(), &mut snap.items, now, &mut failures);
        } else {
            snap.status = PrsStatus::Stale {
                last_ok_utc: list.captured_utc,
            };
        }
        failures.sort_unstable();
        failures.dedup_by_key(|f| f.0);
        snap.failures = failures;
        snap
    }
}

fn check_beat(
    reading: &mut Reading<u64>,
    dir: &Path,
    now: u64,
    failures: &mut Vec<(&'static str, u64)>,
) -> Option<u64> {
    let beat = heartbeat_at(&dir.join("pulls.heartbeat"), now);
    let last = reading.update(
        beat.filter(|t| now - t <= 600),
        "PR watcher heartbeat",
        now,
        failures,
    );
    beat.or(last.copied())
}
#[cfg(test)]
mod tests;
