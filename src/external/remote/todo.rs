mod live;
mod stuck;

use crate::{
    domain::{
        agents::name_format::NameFormat,
        remote::todo::{StuckInput, TodoInputs, TodoSnapshot, project, wait_key},
        settings::Values,
        todo::follow::Row,
    },
    external::todo::read::{
        ReadRows, paths as todo_paths, queue as queue_dir, read_queued, read_rows,
    },
    paths::Paths,
};
pub(super) use live::{Live, PaneChecks};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    time::{Duration, SystemTime},
};

use super::reading::Reading;

#[derive(Default)]
pub(super) struct Readings {
    pub(super) pane_checks: PaneChecks,
    settings: Reading<NameFormat>,
    waits: Reading<ReadRows>,
    todo: Reading<bool>,
    workers: Reading<bool>,
    queue: Reading<Vec<Row>>,
    roster: Roster,
}

#[derive(Default)]
struct Roster {
    agents: Reading<stuck::Panes>,
    questions: Reading<Vec<(String, Row)>>,
    workers: Reading<BTreeMap<String, StuckInput>>,
}

impl Readings {
    pub(super) fn settings_error(&self, now: u64) -> (&'static str, u64) {
        let since = match self.settings {
            Reading::Stale { since, .. } | Reading::Unavailable(since) => since,
            Reading::Live(_) | Reading::Initial => now,
        };
        ("Settings", since)
    }

    pub(super) fn resolve_owners(&self, snap: &mut crate::domain::remote::prs::PrsSnapshot) {
        let roster = &self.roster.agents;
        if snap.items.iter().any(|item| !item.owner.is_empty())
            && let Reading::Stale { since, .. } | Reading::Unavailable(since) = roster
        {
            snap.failures.push(("PR owners", *since));
        }
        for item in snap.items.iter_mut().filter(|item| !item.owner.is_empty()) {
            let label = roster
                .last()
                .and_then(|panes| panes.owners.get(&item.owner));
            item.owner = label.cloned().unwrap_or_else(|| "Owner unavailable".into());
        }
    }
}

impl Readings {
    pub(super) fn collect(
        &mut self,
        paths: &Paths,
        config: Option<(&Values, NameFormat)>,
        live: Option<Live>,
        now: u64,
    ) -> TodoSnapshot {
        let dir = paths.orch.state("watchers");
        let mut failures = vec![];
        self.watchers(&dir, now, &mut failures);
        let read = self.read_waits(paths, config.as_ref().map(|(v, _)| *v), now);
        let format = self.settings.update(
            config.map(|(_, format)| format),
            "Settings",
            now,
            &mut failures,
        );
        let empty = ReadRows::default();
        let waits = self
            .waits
            .update(read, "To-do files", now, &mut failures)
            .unwrap_or(&empty);
        let answers = read_queued(&queue_dir(paths)).ok();
        let queue = self
            .queue
            .update(answers, "Answer queue", now, &mut failures);
        let (stuck, mut open) =
            self.roster
                .collect(live, &dir, now, &mut failures, waits.open.clone());
        let queued = merge_queue(&mut open, queue);
        let mut snap = project(&TodoInputs {
            open_rows: &open,
            due_ids: &waits.due,
            snoozed: waits.snoozed,
            queued_item_ids: &queued,
            stuck: &stuck,
            format,
            now_utc: now,
        });
        snap.failures = failures;
        snap
    }
}
impl Roster {
    fn collect(
        &mut self,
        live: Option<Live>,
        dir: &Path,
        now: u64,
        failures: &mut Vec<(&'static str, u64)>,
        mut open: Vec<Row>,
    ) -> (Vec<StuckInput>, Vec<Row>) {
        let (panes, questions) = live.map_or((None, None), |l| (Some(l.panes), l.questions));
        let agents = self.agents.update(panes, "Herdr", now, failures);
        let questions = self
            .questions
            .update(questions, "Pane questions", now, failures);
        let alerts = stuck::read(&dir.join("workers.json"), now);
        let workers = self
            .workers
            .update(alerts.ok(), "Worker status", now, failures);
        let seen = live::merge(&mut open, questions, agents);
        (stuck::collect(agents, workers, seen), open)
    }
}

fn merge_queue(open: &mut Vec<Row>, queue: Option<&Vec<Row>>) -> HashSet<String> {
    let mut seen: HashSet<_> = open.iter().map(wait_key).collect();
    let mut queued = HashSet::new();
    for row in queue.into_iter().flatten() {
        let key = wait_key(row);
        if seen.insert(key.clone()) {
            open.push(row.clone());
        }
        queued.insert(key);
    }
    queued
}

impl Readings {
    fn read_waits(&self, paths: &Paths, values: Option<&Values>, now: u64) -> Option<ReadRows> {
        let files = todo_paths(paths, values?);
        let rows = read_rows(&files, Duration::from_secs(now).as_secs_f64()).ok()?;
        (rows.published || !self.waits.last().is_some_and(|old| old.published)).then_some(rows)
    }

    fn watchers(&mut self, dir: &Path, now: u64, failures: &mut Vec<(&'static str, u64)>) {
        let todo = heartbeat(&dir.join("todo.heartbeat"), now);
        let workers = heartbeat(&dir.join("workers.heartbeat"), now);
        let fresh = todo == Some(false) && workers == Some(false);
        for (reading, result, label) in [
            (&mut self.todo, todo, "To-do watcher"),
            (&mut self.workers, workers, "Worker watcher"),
        ] {
            let optional = fresh && matches!(reading, Reading::Initial);
            if !optional {
                reading.update(result.filter(|present| *present), label, now, failures);
            }
        }
    }
}

fn heartbeat(path: &Path, now: u64) -> Option<bool> {
    let meta = match path.metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(false),
        result => result.ok()?,
    };
    let stamp = meta
        .modified()
        .ok()?
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs();
    (meta.is_file() && now.saturating_sub(stamp) <= 900).then_some(true)
}

#[cfg(test)]
pub(super) fn poll(
    cache: &mut Readings,
    paths: &Paths,
    live: Option<Live>,
    now: u64,
) -> TodoSnapshot {
    cache.collect(
        paths,
        Some((&Values::default(), NameFormat::default())),
        live,
        now,
    )
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_recovery;

#[cfg(test)]
mod sources;
