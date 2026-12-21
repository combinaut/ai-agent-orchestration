use std::time::{Duration, SystemTime};

use super::super::{Clock, Happening, JobRunner, Processes, Slots};
use super::{Event, Job};

/// Longest wait for a job event, so wall-clock jumps are noticed.
const LONGEST_NAP: Duration = Duration::from_secs(30);

impl<P: Processes, C: Clock> Slots<'_, P, C> {
    pub(super) fn supervise(&self, job: &Job<'_>, runner: &impl JobRunner) -> u8 {
        let mut long_run = self.settings.long_run.map(|limit| job.started + limit);
        loop {
            let nap = self.next_check(job, &mut long_run);
            if let Some(outcome) = runner.next(nap) {
                return self.job_status(job, outcome);
            }
        }
    }

    fn next_check(&self, job: &Job<'_>, long_run: &mut Option<SystemTime>) -> Duration {
        let now = self.clock.now();
        if long_run.take_if(|limit| *limit <= now).is_some() {
            let elapsed = now.duration_since(job.started).unwrap_or_default();
            self.emit(job.request, job.pid, Event::RunLong { elapsed });
        }
        long_run
            .and_then(|limit| limit.duration_since(now).ok())
            .map_or(LONGEST_NAP, |left| left.min(LONGEST_NAP))
    }

    fn job_status(&self, job: &Job<'_>, outcome: Happening) -> u8 {
        let elapsed = self
            .clock
            .now()
            .duration_since(job.started)
            .unwrap_or_default();
        let (code, event) = match outcome {
            Happening::JobEnded(0) => return 0,
            Happening::JobEnded(code) => (code, Event::Fail { code, elapsed }),
            Happening::Interrupted(signal) if !self.processes.is_live(job.pid) => {
                return signal.exit_code();
            }
            Happening::Interrupted(signal) => {
                let code = signal.exit_code();
                (code, Event::Killed { code, elapsed })
            }
        };
        self.emit(job.request, job.pid, event);
        code
    }
}
