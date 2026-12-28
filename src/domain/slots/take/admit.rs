use std::io::ErrorKind;
use std::time::Duration;

use super::super::admission::{self, Admission};
use super::super::{Clock, FolderLock, JobRunner, Processes, SlotError, SlotName, Slots};
use super::{Event, Job, Request};

impl<P: Processes, C: Clock> Slots<'_, P, C> {
    /// Rechecks capacity after every lost lock.
    pub(super) fn admit<'a>(
        &self,
        request: &'a Request,
        runner: &impl JobRunner,
    ) -> Result<Job<'a>, SlotError> {
        let deadline = self.clock.now() + request.wait;
        let mut announced = false;
        let max = self.settings.max;
        loop {
            let lock = self
                .lock(deadline, |time| runner.pause(time))?
                .ok_or_else(|| self.need_slot(request))?;
            let used = self.check_capacity(&request.name)?;
            let retry = Duration::from_secs(5 + self.clock.jitter(6));
            let decision = admission::decide(used, max, self.clock.now(), deadline, retry);
            if decision == Admission::Run
                && let Some(job) = self.start(request, runner, &lock)?
            {
                return Ok(job);
            }
            drop(lock);
            if !announced && matches!(decision, Admission::RetryIn(_)) {
                runner.waiting();
            }
            if decision != Admission::Run && !announced {
                self.emit(request, self.processes.own_id(), Event::Wait { used, max });
                announced = true;
            }
            match decision {
                Admission::Run if self.clock.now() < deadline => {}
                Admission::RetryIn(time) => runner.pause(time)?,
                _ => return Err(self.need_slot(request)),
            }
        }
    }

    fn need_slot(&self, request: &Request) -> SlotError {
        SlotError::NeedSlot {
            name: request.name.clone(),
            waited: request.wait.as_secs(),
            max: self.settings.max,
        }
    }

    fn check_capacity(&self, name: &SlotName) -> Result<usize, SlotError> {
        let used = self.sweep()?;
        if admission::claim(
            name,
            &self.settings.dir,
            self.files.occupant(name),
            self.processes,
        )? {
            self.files.remove(name.as_ref())?;
        }
        Ok(used)
    }

    /// Starts the job and publishes its slot. Call it with the lock held.
    fn start<'a>(
        &self,
        request: &'a Request,
        runner: &impl JobRunner,
        lock: &FolderLock,
    ) -> Result<Option<Job<'a>>, SlotError> {
        let name = &request.name;
        let started = self.clock.now();
        let (pid, gate) = runner
            .start(&request.command)
            .map_err(|error| self.start_error(request, &error))?;
        let birth = self.processes.identity(pid).map(|it| it.start);
        let watch = |error: std::io::Error| SlotError::CannotWatch(error.to_string());
        let result = self.files.publish(lock, name, pid);
        let Ok(Some(slot)) = result else {
            runner.cancel(gate).map_err(watch)?;
            return result.map(|_| None);
        };
        if !lock.held() || !self.files.owns(name, pid, &slot) {
            runner.cancel(gate).map_err(watch)?;
            return Ok(None);
        }
        self.files.save_note(name, &request.note);
        let saved = birth
            .as_ref()
            .is_some_and(|start| self.files.save_start(name, pid, start));
        if !lock.held() || !self.files.owns(name, pid, &slot) {
            runner.cancel(gate).map_err(watch)?;
            return Ok(None);
        }
        runner.permit(gate).map_err(watch)?;
        Ok(Some(Job {
            request,
            pid,
            started,
            birth,
            saved,
            slot,
        }))
    }

    fn start_error(&self, request: &Request, error: &std::io::Error) -> SlotError {
        let code = if error.kind() == ErrorKind::NotFound {
            127
        } else {
            126
        };
        self.emit(
            request,
            self.processes.own_id(),
            Event::Fail {
                code,
                elapsed: Duration::ZERO,
            },
        );
        SlotError::CannotRun {
            command: request
                .command
                .first()
                .map_or_default(|program| program.display().to_string()),
            problem: error.to_string(),
            code,
        }
    }
}
