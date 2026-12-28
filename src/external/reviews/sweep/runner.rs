use super::{Outcome, process};
use crate::domain::reviews::sweep::jobs::{Answer, Job};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};
pub(super) struct Pool<'a> {
    pub runtime: &'a str,
    pub model: &'a str,
    pub folder: &'a Path,
    pub concurrency: usize,
    pub timeout: Duration,
    pub deadline: Instant,
    pub retries: AtomicUsize,
    pub signal: &'a AtomicUsize,
    pub failed: AtomicBool,
}
const AGENT_FAILURE: u8 = 4;
fn reserve(answer: Answer, budget: &AtomicUsize) -> Result<Answer, String> {
    let bytes = serde_json::to_vec(&answer.values).map_err(|e| e.to_string())?;
    budget
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            n.checked_sub(bytes.len())
        })
        .map_err(|_| "agent answers exceed 16 MiB".to_owned())?;
    Ok(answer)
}
impl Pool<'_> {
    pub(super) fn run(&self, jobs: &[Job]) -> Outcome<Vec<Answer>> {
        self.schedule(jobs, |job| self.attempt(job, process::run))
            .map_err(|e| (AGENT_FAILURE, e))
    }
    fn schedule(
        &self,
        jobs: &[Job],
        run: impl Fn(&Job) -> Result<Answer, String> + Sync,
    ) -> Result<Vec<Answer>, String> {
        let next = AtomicUsize::new(0);
        let budget = AtomicUsize::new(16 * 1024 * 1024);
        let worker = || self.drain(jobs, &next, &budget, &run);
        let results = thread::scope(|scope| {
            let tasks = (0..self.concurrency.min(jobs.len()))
                .map(|_| scope.spawn(worker))
                .collect::<Vec<_>>();
            tasks
                .into_iter()
                .map(|task| {
                    task.join()
                        .unwrap_or_else(|_| Err("agent supervisor failed".into()))
                })
                .collect::<Vec<_>>()
        });
        if let Some(e) = results
            .iter()
            .filter_map(|r| r.as_ref().err())
            .find(|s| !s.ends_with("cancelled"))
        {
            return Err(e.clone());
        }
        let mut answers = results
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        answers.sort_unstable_by_key(|(index, _)| *index);
        Ok(answers.into_iter().map(|(_, answer)| answer).collect())
    }
    fn drain(
        &self,
        jobs: &[Job],
        next: &AtomicUsize,
        budget: &AtomicUsize,
        run: &impl Fn(&Job) -> Result<Answer, String>,
    ) -> Result<Vec<(usize, Answer)>, String> {
        let mut answers = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(index) else {
                return Ok(answers);
            };
            self.check()?;
            let answer = run(job)
                .and_then(|answer| reserve(answer, budget))
                .inspect_err(|_| self.failed.store(true, Ordering::Release))?;
            answers.push((index, answer));
        }
    }
    pub(super) fn check(&self) -> Result<(), String> {
        if self.failed.load(Ordering::Acquire) || self.signal.load(Ordering::Acquire) != 0 {
            return Err("cancelled".into());
        }
        if Instant::now() >= self.deadline {
            return Err("the sweep passed its time limit".into());
        }
        Ok(())
    }
    fn attempt(
        &self,
        job: &Job,
        run: impl Fn(&Pool<'_>, &Job) -> Result<Answer, String>,
    ) -> Result<Answer, String> {
        self.check()?;
        let once = || run(self, job).map_err(|e| format!("{}: {e}", job.name));
        let first = match once() {
            Ok(a) => return Ok(a),
            Err(e) => e,
        };
        let retry = self.check().is_ok()
            && self
                .retries
                .try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
                .is_ok();
        if retry {
            eprintln!("RETRY {first}");
            once()
        } else {
            Err(first)
        }
    }
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
