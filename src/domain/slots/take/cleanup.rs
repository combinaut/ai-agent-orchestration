use std::time::Duration;

use super::super::{Clock, POLL, PidField, Processes, Signal, Slots};
use super::Job;

const CLEANUP_LOCK_WAIT: Duration = Duration::from_secs(1);
const KILL_WAIT: Duration = Duration::from_secs(1);

impl<P: Processes, C: Clock> Slots<'_, P, C> {
    /// Ends what is left of the job and frees its slot.
    pub(super) fn clean_up(&self, job: &Job<'_>) {
        if !self.end_group(job) {
            return;
        }
        let name = &job.request.name;
        let deadline = self.clock.now() + CLEANUP_LOCK_WAIT;
        let lock = self.lock(deadline, |time| {
            self.clock.sleep(time);
            Ok(())
        });
        let Ok(Some(lock)) = lock else {
            return;
        };
        if lock.held() && self.owns_slot(job) {
            let _ = self.files.remove(name.as_ref());
        }
    }

    fn owns_slot(&self, job: &Job<'_>) -> bool {
        let name = &job.request.name;
        if !self.files.owns(name, job.pid, &job.slot) {
            return false;
        }
        if !job.saved {
            return true;
        }
        let Some(saved) = self.files.saved_start(name) else {
            return false;
        };
        Some(saved.start) == job.birth && saved.pid == PidField::Valid(job.pid)
    }

    fn signal_group(&self, job: &Job<'_>, signal: Signal) -> bool {
        let group = job.pid;
        if self.processes.is_live(group)
            && self
                .processes
                .identity(group)
                .is_none_or(|id| Some(id.start) != job.birth)
        {
            return false;
        }
        self.processes.signal_group(group, signal);
        true
    }

    fn end_group(&self, job: &Job<'_>) -> bool {
        let gone = || !self.processes.is_group_live(job.pid);
        if gone() {
            return true;
        }
        if !self.signal_group(job, Signal::Terminate) {
            return false;
        }
        if self.wait_until(self.settings.kill_grace, gone) {
            return true;
        }
        self.escalate_group(job)
    }

    fn escalate_group(&self, job: &Job<'_>) -> bool {
        let deadline = self.clock.now() + KILL_WAIT;
        while self.processes.is_group_live(job.pid) {
            if !self.signal_group(job, Signal::Kill) {
                return false;
            }
            if !self.processes.is_group_live(job.pid) {
                return true;
            }
            if self.clock.now() >= deadline {
                return false;
            }
            self.clock.sleep(POLL);
        }
        true
    }
}
