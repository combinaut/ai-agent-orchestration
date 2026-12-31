mod live;
mod stuck;

use crate::{
    domain::{
        agents::name_format::NameFormat,
        remote::todo::{StuckInput, TodoInputs, TodoSnapshot, project, wait_key},
        settings::Values,
        todo::follow::Row,
    },
    external::todo::read::{ReadRows, paths as todo_paths, read_queued, read_rows},
    paths::Paths,
};
pub(super) use live::Live;
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    time::{Duration, SystemTime},
};

#[derive(Default)]
enum Reading<T> {
    Live(T),
    Stale {
        last: T,
        since: u64,
    },
    Unavailable(u64),
    #[default]
    Initial,
}

impl<T> Reading<T> {
    fn update(
        &mut self,
        value: Option<T>,
        name: &'static str,
        now: u64,
        failures: &mut Vec<(&'static str, u64)>,
    ) -> Option<&T> {
        if let Some(value) = value {
            *self = Self::Live(value);
        } else {
            *self = match std::mem::take(self) {
                Self::Live(last) => Self::Stale { last, since: now },
                Self::Initial => Self::Unavailable(now),
                previous => previous,
            };
        }
        match self {
            Self::Live(value) => Some(value),
            Self::Stale { last, since } => {
                failures.push((name, *since));
                Some(last)
            }
            Self::Unavailable(since) => {
                failures.push((name, *since));
                None
            }
            Self::Initial => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Readings {
    waits: Reading<ReadRows>,
    queue: Reading<Vec<Row>>,
    roster: Roster,
}

#[derive(Default)]
struct Roster {
    agents: Reading<Vec<stuck::Pane>>,
    questions: Reading<Vec<(String, Row)>>,
    workers: Reading<BTreeMap<String, StuckInput>>,
}

impl Readings {
    pub(super) fn collect(
        &mut self,
        paths: &Paths,
        values: &Values,
        format: &NameFormat,
        live: Option<Live>,
        now: u64,
    ) -> TodoSnapshot {
        let files = todo_paths(paths, values);
        let dir = paths.orch.state("watchers");
        let mut failures = vec![];
        let empty = ReadRows::default();
        let read = read_rows(&files, Duration::from_secs(now).as_secs_f64());
        let waits = self
            .waits
            .update(read.ok(), "To-do files", now, &mut failures)
            .unwrap_or(&empty);
        let queue = self.queue.update(
            read_queued(&files.queue).ok(),
            "Answer queue",
            now,
            &mut failures,
        );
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
            watcher_stale_utc: stale_heartbeat(&dir.join("todo.heartbeat"), now),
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
        let (panes, questions) = live
            .map(|l| (Some(l.panes), l.questions))
            .unwrap_or_default();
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
            open.push(row.clone())
        }
        queued.insert(key);
    }
    queued
}

fn stale_heartbeat(path: &Path, now_utc: u64) -> Option<u64> {
    let modified = path.metadata().ok()?.modified().ok()?;
    let stamp = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs();
    (now_utc.saturating_sub(stamp) > 900).then_some(stamp)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_recovery;
