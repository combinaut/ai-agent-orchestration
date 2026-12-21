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
impl Pool<'_> {
    pub(super) fn run(&self, jobs: &[Job]) -> Outcome<Vec<Answer>> {
        let mut out = Vec::new();
        let mut budget = 16_usize * 1024 * 1024;
        for batch in jobs.chunks(self.concurrency) {
            let mut answers = self.batch(batch)?;
            budget = answers.iter().try_fold(budget, |left, answer| {
                let bytes = serde_json::to_vec(&answer.values).map_err(|e| (4, e.to_string()))?;
                left.checked_sub(bytes.len())
                    .ok_or_else(|| (4, "agent answers exceed 16 MiB".to_owned()))
            })?;
            out.append(&mut answers);
        }
        Ok(out)
    }
    fn batch(&self, jobs: &[Job]) -> Outcome<Vec<Answer>> {
        let results = thread::scope(|scope| {
            let tasks = jobs
                .iter()
                .map(|job| scope.spawn(|| self.attempt(job)))
                .collect::<Vec<_>>();
            tasks
                .into_iter()
                .map(|t| {
                    t.join()
                        .unwrap_or_else(|_| Err("agent supervisor failed".into()))
                })
                .collect::<Vec<_>>()
        });
        if let Some(e) = results
            .iter()
            .filter_map(|r| r.as_ref().err())
            .find(|s| !s.ends_with("cancelled"))
        {
            return Err((4, e.clone()));
        }
        results
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| (4, e))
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
    fn attempt(&self, job: &Job) -> Result<Answer, String> {
        self.check()?;
        let once = || process::run(self, job).map_err(|e| format!("{}: {e}", job.name));
        let first = match once() {
            Ok(a) => return Ok(a),
            Err(e) => e,
        };
        let retry = self.check().is_ok()
            && self
                .retries
                .try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
                .is_ok();
        let result = if retry {
            eprintln!("RETRY {first}");
            once()
        } else {
            Err(first)
        };
        if result.is_err() {
            self.failed.store(true, Ordering::Release);
        }
        result
    }
}
