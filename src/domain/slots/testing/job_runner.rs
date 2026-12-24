use std::ffi::OsString;
use std::io;
use std::time::Duration;

use super::{JOB, World, id};
use crate::domain::slots::{Happening, JobRunner, ProcessId};

impl World {
    pub(crate) fn first_job_wait(&self) -> Option<Duration> {
        self.first_job_wait.get()
    }

    pub(crate) fn report(&self, happening: Happening) {
        self.happenings.borrow_mut().push_back(happening);
    }

    pub(crate) fn fail_start(&self, kind: io::ErrorKind) {
        self.start_error.set(Some(kind));
    }

    pub(crate) fn displace_on_start(&self) {
        self.on_start(|world| {
            world.free_lock();
            world.hold_lock();
        });
    }

    pub(crate) fn on_start(&self, action: fn(&Self)) {
        self.on_start.set(Some(action));
    }
}

impl JobRunner for World {
    type Gate = ();
    fn start(&self, _: &[OsString]) -> io::Result<(ProcessId, ())> {
        assert!(self.is_locked(), "a job starts under the lock");
        if let Some(kind) = self.start_error.get() {
            return Err(kind.into());
        }
        if let Some(action) = self.on_start.take() {
            action(self);
        }
        self.add_process(JOB);
        Ok((id(JOB), ()))
    }

    fn cancel(&self, (): ()) -> io::Result<()> {
        self.processes.borrow_mut().remove(&id(JOB));
        Ok(())
    }

    fn permit(&self, (): ()) -> io::Result<()> {
        if let Some(action) = self.on_permit.take() {
            action(self);
        }
        assert_eq!(self.slot("a-job").as_deref(), Some("500"));
        assert!(self.is_locked());
        Ok(())
    }

    fn next(&self, limit: Duration) -> Option<Happening> {
        if self.first_job_wait.get().is_none() {
            self.first_job_wait.set(Some(limit));
        }
        let limit = self.now.get() + limit;
        loop {
            let happening = self.happenings.borrow_mut().pop_front();
            if happening.is_some() || self.now.get() >= limit {
                return happening;
            }
            self.step(limit);
        }
    }
}
