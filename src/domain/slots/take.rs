use super::FolderLock;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::time::{Duration, SystemTime};

use thiserror::Error;

use super::admission::{self, Admission};
use super::event::Event;
use super::{
    Clock, Happening, JobRunner, Note, ProcessId, Processes, Signal, SlotError, SlotName, Slots,
};

/// Longest wait for a job event, so wall-clock jumps are noticed.
const LONGEST_NAP: Duration = Duration::from_secs(30);
const CLEANUP_LOCK_WAIT: Duration = Duration::from_secs(1);
const KILL_WAIT: Duration = Duration::from_secs(1);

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
}

impl<P: Processes, C: Clock> Slots<'_, P, C> {
    /// Waits for a place, runs the job in it and returns the job's status.
    pub(crate) fn take(
        &self,
        request: &Request,
        runner: &impl JobRunner,
        warn: impl FnOnce(NoStartTime),
    ) -> Result<u8, SlotError> {
        let lock = self.admit(request, runner)?;
        let job = self.start(request, runner, warn)?;
        drop(lock);
        let code = self.supervise(&job, runner);
        self.clean_up(&job);
        Ok(code)
    }

    /// Returns the lock with a place free and the name unused.
    fn admit(&self, request: &Request, runner: &impl JobRunner) -> Result<FolderLock, SlotError> {
        let name = &request.name;
        let max = self.settings.max;
        let need_slot = || SlotError::NeedSlot {
            name: name.clone(),
            waited: request.wait.as_secs(),
            max,
        };
        let pause = |time| match runner.next(time) {
            Some(Happening::Interrupted(interrupt)) => Err(SlotError::Interrupted(interrupt)),
            Some(Happening::JobEnded(_)) | None => Ok(()),
        };
        let deadline = self.clock.now() + request.wait;
        let mut announced = false;
        loop {
            let lock = self.lock(deadline, pause)?.ok_or_else(need_slot)?;
            let used = self.sweep()?;
            if admission::claim(name, self.files.occupant(name), self.processes)? {
                self.files.remove(name.as_ref())?;
            }
            let retry = Duration::from_secs(5 + self.clock.jitter(6));
            let admission = admission::decide(used, max, self.clock.now(), deadline, retry);
            if admission == Admission::Run {
                return Ok(lock);
            }
            drop(lock);
            if !announced {
                announced = true;
                self.emit(request, self.processes.own_id(), Event::Wait { used, max });
            }
            match admission {
                Admission::RetryIn(time) => pause(time)?,
                Admission::Run | Admission::GiveUp => return Err(need_slot()),
            }
        }
    }

    /// Starts the job and publishes its slot. Call it with the lock held.
    fn start<'a>(
        &self,
        request: &'a Request,
        runner: &impl JobRunner,
        warn: impl FnOnce(NoStartTime),
    ) -> Result<Job<'a>, SlotError> {
        let name = &request.name;
        let started = self.clock.now();
        let pid = runner.start(&request.command).map_err(|error| {
            let code = match error.kind() {
                ErrorKind::NotFound => 127,
                _ => 126,
            };
            let elapsed = Duration::ZERO;
            self.emit(
                request,
                self.processes.own_id(),
                Event::Fail { code, elapsed },
            );
            SlotError::CannotRun {
                command: request
                    .command
                    .first()
                    .map_or_default(|program| program.display().to_string()),
                problem: error.to_string(),
                code,
            }
        })?;
        let identity = self.processes.identity(pid);
        self.files.save_note(name, &request.note);
        let saved = identity.is_some_and(|it| self.files.save_start(name, pid, &it.start));
        if let Err(error) = self.files.publish(name, pid) {
            self.end_group(pid);
            // The slot cannot be written, so its note may stay too.
            let _ = self.files.remove(name.as_ref());
            return Err(error);
        }
        if !saved && self.processes.is_live(pid) {
            let name = name.clone();
            warn(NoStartTime { name, pid });
        }
        Ok(Job {
            request,
            pid,
            started,
        })
    }

    /// Returns the status of the job, or of the signal that stopped it.
    fn supervise(&self, job: &Job<'_>, runner: &impl JobRunner) -> u8 {
        let mut long_run = self.settings.long_run.map(|limit| job.started + limit);
        loop {
            let now = self.clock.now();
            let elapsed = now.duration_since(job.started).unwrap_or_default();
            if long_run.take_if(|limit| *limit <= now).is_some() {
                self.emit(job.request, job.pid, Event::RunLong { elapsed });
            }
            let nap = long_run
                .and_then(|limit| limit.duration_since(now).ok())
                .map_or(LONGEST_NAP, |left| left.min(LONGEST_NAP));
            let happening = runner.next(nap);
            let now = self.clock.now();
            let elapsed = now.duration_since(job.started).unwrap_or_default();
            match happening {
                None => {}
                Some(Happening::JobEnded(0)) => return 0,
                Some(Happening::JobEnded(code)) => {
                    self.emit(job.request, job.pid, Event::Fail { code, elapsed });
                    return code;
                }
                Some(Happening::Interrupted(interrupt)) => {
                    let code = interrupt.exit_code();
                    if self.processes.is_live(job.pid) {
                        self.emit(job.request, job.pid, Event::Killed { code, elapsed });
                    }
                    return code;
                }
            }
        }
    }

    /// Ends what is left of the job and frees its slot.
    fn clean_up(&self, job: &Job<'_>) {
        self.end_group(job.pid);
        let name = &job.request.name;
        let deadline = self.clock.now() + CLEANUP_LOCK_WAIT;
        let lock = self.lock(deadline, |time| {
            self.clock.sleep(time);
            Ok(())
        });
        // A slot left behind is dead, so the next count removes it.
        if let Ok(Some(_lock)) = lock
            && self.files.occupant(name).pid() == Some(job.pid)
        {
            let _ = self.files.remove(name.as_ref());
        }
    }

    fn end_group(&self, group: ProcessId) {
        if !self.processes.is_group_live(group) {
            return;
        }
        self.processes.signal_group(group, Signal::Terminate);
        let gone = || !self.processes.is_group_live(group);
        if !self.wait_until(self.settings.kill_grace, gone) {
            // A process forked during one KILL gets the next one.
            self.wait_until(KILL_WAIT, || {
                self.processes.signal_group(group, Signal::Kill);
                gone()
            });
        }
    }

    fn emit(&self, request: &Request, pid: ProcessId, event: Event) {
        let line = event.line(self.clock.now(), &request.name, pid, &request.note);
        self.files.append_event(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Interrupt;
    use super::super::testing::{JOB, World, request};
    use super::*;

    fn take(world: &World, wait: u64) -> Result<u8, SlotError> {
        let no_warning = |warning| panic!("{warning}");
        world.slots().take(&request(wait), world, no_warning)
    }

    fn assert_free(world: &World) {
        assert_eq!(world.slot("a-job"), None);
        assert_eq!(world.note("a-job"), None);
        assert_eq!(world.start_of("a-job"), None);
        assert!(!world.is_locked());
    }

    #[test]
    fn job_holds_its_slot_until_it_ends() {
        let world = World::new();
        world.after(5, |world| {
            assert_eq!(world.slot("a-job").unwrap(), "500");
            assert_eq!(world.note("a-job").unwrap(), "unit tests");
            assert_eq!(world.start_of("a-job").unwrap(), "start-500");
            assert!(!world.is_locked());
            world.end(JOB, 0);
        });
        assert_eq!(take(&world, 0), Ok(0));
        assert_free(&world);
        assert_eq!(world.events().len(), 0);
    }

    #[test]
    fn failing_job_writes_one_line_and_keeps_its_status() {
        for code in [3, 137, 143] {
            let world = World::new();
            world.after(93, move |world| world.end(JOB, code));
            assert_eq!(take(&world, 0), Ok(code));
            assert_eq!(
                world.events(),
                [format!(
                    "93 SLOT FAIL a-job pid=500 code={code} elapsed=93s note=unit tests"
                )]
            );
            assert_free(&world);
        }
    }

    #[test]
    fn full_house_ends_with_need_slot_and_one_wait_line() {
        let mut world = World::new();
        world.settings.max = 1;
        world.add_process(12);
        world.add_slot("b-holder", "12");
        let error = take(&world, 1800).unwrap_err();
        assert_eq!(error.exit_code(), 75);
        assert_eq!(
            error.to_string(),
            "NEED SLOT: a-job waited 1800s for one of 1 heavy slots"
        );
        assert_eq!(world.elapsed(), Duration::from_mins(30));
        assert_eq!(
            world.events(),
            ["0 SLOT WAIT a-job pid=400 slots=1/1 note=unit tests"]
        );
        assert_eq!(world.slot_names(), ["b-holder"]);
    }

    #[test]
    fn waiting_job_runs_when_a_place_gets_free() {
        let mut world = World::new();
        world.settings.max = 1;
        world.add_process(12);
        world.add_slot("b-holder", "12");
        world.after(12, |world| world.end(12, 0));
        world.after(20, |world| world.end(JOB, 0));
        assert_eq!(take(&world, 40), Ok(0));
        assert_eq!(world.events().len(), 1);
        assert_eq!(world.slot_names().len(), 0);
    }

    #[test]
    fn unreadable_slot_holds_its_place() {
        use std::os::unix::fs::PermissionsExt;
        let mut world = World::new();
        world.settings.max = 1;
        world.add_process(12);
        world.add_slot("b-job", "12");
        std::fs::set_permissions(world.path("b-job"), PermissionsExt::from_mode(0)).unwrap();
        assert_eq!(world.slots().count(), Ok(1));
        assert_eq!(take(&world, 0).unwrap_err().exit_code(), 75);
    }

    #[test]
    fn list_skips_oversized_and_nonregular_notes() {
        let world = World::new();
        world.add_process(12);
        world.add_slot("b-job", "12");
        world.set_note("b-job", &"x".repeat(257));
        assert!(world.slots().list().unwrap()[0].contains("note=- "));
        world.remove_slot(".notes/b-job");
        std::fs::create_dir(world.path(".notes/b-job")).unwrap();
        assert!(world.slots().list().unwrap()[0].contains("note=- "));
        assert_eq!(world.slots().count(), Ok(1));
    }

    #[test]
    fn dead_slots_do_not_take_a_place() {
        let mut world = World::new();
        world.settings.max = 1;
        world.add_slot("b-dead", "12");
        world.after(1, |world| world.end(JOB, 0));
        assert_eq!(take(&world, 0), Ok(0));
    }

    #[test]
    fn wait_limit_bounds_a_held_lock() {
        for wait in [0, 5] {
            let world = World::new();
            world.hold_lock();
            assert_eq!(take(&world, wait).unwrap_err().exit_code(), 75);
            assert_eq!(world.elapsed(), Duration::from_secs(wait));
        }
    }

    #[test]
    fn used_name_is_refused() {
        for (content, message) in [
            ("12", "heavy-slot: slot a-job is already live (pid 12)"),
            ("rubbish", "heavy-slot: slot a-job already exists"),
        ] {
            let world = World::new();
            world.add_process(12);
            world.add_slot("a-job", content);
            let error = take(&world, 0).unwrap_err();
            assert_eq!(
                (error.exit_code(), error.to_string()),
                (65, message.to_owned())
            );
            assert_eq!(world.slot("a-job").unwrap(), content);
        }
    }

    #[test]
    fn only_a_dead_link_gives_its_name_away() {
        for (content, status) in [("999", Ok(0)), ("999 unknown", Err(65)), ("12", Err(65))] {
            let world = World::new();
            world.add_process(12);
            world.add_link("a-job", content);
            world.after(1, |world| world.end(JOB, 0));
            let result = take(&world, 0).map_err(|error| error.exit_code());
            assert_eq!(result, status);
        }
    }

    #[test]
    fn signal_ends_the_whole_group() {
        for (interrupt, code) in [
            (Interrupt::Hangup, 129),
            (Interrupt::Keyboard, 130),
            (Interrupt::Terminate, 143),
        ] {
            let world = World::new();
            world.after(3, |world| world.add_group_member(JOB, JOB + 1));
            world.after(12, move |world| {
                world.report(Happening::Interrupted(interrupt));
            });
            assert_eq!(take(&world, 0), Ok(code));
            assert_eq!(
                world.events(),
                [format!(
                    "12 SLOT KILLED a-job pid=500 code={code} elapsed=12s note=unit tests"
                )]
            );
            assert!(!world.processes_in_group(JOB));
            assert_free(&world);
        }
    }

    #[test]
    fn stubborn_job_is_killed_after_the_grace() {
        let world = World::new();
        world.after(1, |world| {
            world.ignore_term(JOB);
            world.report(Happening::Interrupted(Interrupt::Terminate));
        });
        world.after(4, |world| {
            world.report(Happening::Interrupted(Interrupt::Hangup));
        });
        assert_eq!(take(&world, 0), Ok(143));
        assert_eq!(world.elapsed(), Duration::from_secs(11));
        assert_eq!(world.events().len(), 1);
        assert_free(&world);
    }

    #[test]
    fn process_forked_during_the_kill_is_killed_too() {
        let world = World::new();
        world.on_signal(Signal::Kill, |world| world.add_group_member(JOB, JOB + 1));
        world.after(1, |world| {
            world.ignore_term(JOB);
            world.report(Happening::Interrupted(Interrupt::Terminate));
        });
        assert_eq!(take(&world, 0), Ok(143));
        assert!(!world.processes_in_group(JOB));
    }

    #[test]
    fn signal_while_waiting_starts_no_job() {
        let mut world = World::new();
        world.settings.max = 1;
        world.add_process(12);
        world.add_slot("b-holder", "12");
        world.after(2, |world| {
            world.report(Happening::Interrupted(Interrupt::Terminate));
        });
        assert_eq!(take(&world, 60).unwrap_err().exit_code(), 143);
        assert!(!world.is_locked());
        assert_eq!(world.slot_names(), ["b-holder"]);
    }

    #[test]
    fn process_left_behind_is_ended_without_a_line() {
        let world = World::new();
        world.after(1, |world| {
            world.add_group_member(JOB, JOB + 1);
            world.end(JOB, 0);
        });
        assert_eq!(take(&world, 0), Ok(0));
        assert!(!world.processes_in_group(JOB));
        assert_eq!(world.events().len(), 0);
    }

    #[test]
    fn long_run_writes_one_line() {
        for (limit, lines) in [(None, 0), (Some(100), 1), (Some(7200), 0)] {
            let mut world = World::new();
            world.settings.long_run = limit.map(Duration::from_secs);
            world.after(3600, |world| world.end(JOB, 0));
            assert_eq!(take(&world, 0), Ok(0));
            let line = "100 SLOT RUNLONG a-job pid=500 elapsed=100s note=unit tests";
            assert_eq!(world.events(), vec![line; lines]);
        }
    }

    #[test]
    fn slot_of_a_successor_is_left_alone() {
        let world = World::new();
        world.after(1, |world| {
            world.add_slot("a-job", "424242");
            world.set_note("a-job", "theirs");
            world.end(JOB, 0);
        });
        assert_eq!(take(&world, 0), Ok(0));
        assert_eq!(world.slot("a-job").unwrap(), "424242");
        assert_eq!(world.note("a-job").unwrap(), "theirs");
    }

    #[test]
    fn held_lock_at_the_end_keeps_the_slot_and_the_status() {
        let world = World::new();
        world.after(1, |world| {
            world.hold_lock();
            world.add_group_member(JOB, JOB + 1);
            world.end(JOB, 42);
        });
        assert_eq!(take(&world, 0), Ok(42));
        assert_eq!(world.elapsed(), Duration::from_secs(2));
        assert!(world.slot("a-job").is_some());
        assert!(!world.processes_in_group(JOB));
    }

    #[test]
    fn lock_freed_during_cleanup_is_used() {
        let world = World::new();
        world.after(1, |world| {
            world.hold_lock();
            world.end(JOB, 0);
        });
        world.after(1, World::free_lock);
        assert_eq!(take(&world, 0), Ok(0));
        assert_free(&world);
    }

    #[test]
    fn program_that_cannot_start_frees_the_lock() {
        for (kind, code) in [
            (ErrorKind::NotFound, 127),
            (ErrorKind::PermissionDenied, 126),
        ] {
            let world = World::new();
            world.fail_start(kind);
            assert_eq!(take(&world, 0).unwrap_err().exit_code(), code);
            assert_free(&world);
            assert_eq!(
                world.events(),
                [format!(
                    "0 SLOT FAIL a-job pid=400 code={code} elapsed=0s note=unit tests"
                )]
            );
        }
    }

    #[test]
    fn job_without_a_published_slot_is_ended() {
        let world = World::new();
        world.fail_publish();
        assert_eq!(take(&world, 0).unwrap_err().exit_code(), 64);
        assert!(!world.processes_in_group(JOB));
        assert_free(&world);
    }

    #[test]
    fn missing_start_time_is_announced() {
        let world = World::new();
        world.hide_starts();
        world.after(1, |world| world.end(JOB, 7));
        let mut warnings = Vec::new();
        let status = world
            .slots()
            .take(&request(0), &world, |it| warnings.push(it.to_string()));
        assert_eq!(status, Ok(7));
        assert_eq!(
            warnings,
            [
                "heavy-slot: no start time recorded for pid 500; heavy-slot stop will refuse slot a-job"
            ]
        );
    }
}
