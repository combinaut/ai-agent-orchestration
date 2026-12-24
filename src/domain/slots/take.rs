mod admit;
mod cleanup;
mod supervise;
#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::time::{Duration, SystemTime};

use thiserror::Error;

use super::event::Event;
use super::{Clock, JobRunner, Note, ProcessId, Processes, SlotError, SlotName, Slots};

pub(crate) struct Request {
    pub(crate) name: SlotName,
    pub(crate) note: Note,
    pub(crate) wait: Duration,
    pub(crate) command: Vec<OsString>,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error(
    "heavy-slot: no start time recorded for pid {pid}; heavy-slot stop will refuse slot {name}"
)]
pub(crate) struct NoStartTime {
    name: SlotName,
    pid: ProcessId,
}

struct Job<'a> {
    request: &'a Request,
    pid: ProcessId,
    started: SystemTime,
    birth: Option<String>,
    saved: bool,
    slot: std::fs::File,
}

impl<P: Processes, C: Clock> Slots<'_, P, C> {
    /// Waits for a place, runs the job in it and returns the job's status.
    pub(crate) fn take(
        &self,
        request: &Request,
        runner: &impl JobRunner,
        warn: impl FnOnce(NoStartTime),
    ) -> Result<u8, SlotError> {
        let job = self.admit(request, runner)?;
        if !job.saved && self.processes.is_live(job.pid) {
            warn(NoStartTime {
                name: request.name.clone(),
                pid: job.pid,
            });
        }
        let code = self.supervise(&job, runner);
        self.clean_up(&job);
        Ok(code)
    }

    fn emit(&self, request: &Request, pid: ProcessId, event: Event) {
        let line = event.line(self.clock.now(), &request.name, pid, &request.note);
        self.files.append_event(&line);
    }
}
