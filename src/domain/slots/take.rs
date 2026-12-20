use super::FolderLock;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::time::{Duration, SystemTime};

use thiserror::Error;

use super::admission::{self, Admission};
use super::event::Event;
use super::{
    Clock, Happening, JobRunner, Note, PidField, ProcessId, Processes, Signal, SlotError, SlotName,
    Slots,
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

    /// Rechecks capacity after every lost lock.
    fn admit<'a>(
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
        if admission::claim(name, self.files.occupant(name), self.processes)? {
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

    fn supervise(&self, job: &Job<'_>, runner: &impl JobRunner) -> u8 {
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

    /// Ends what is left of the job and frees its slot.
    fn clean_up(&self, job: &Job<'_>) {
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
            self.clock.sleep(super::POLL);
        }
        true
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
        world.sleep(Duration::from_secs(60));
        world.add_slot("b-job", "12");
        std::fs::set_permissions(world.path("b-job"), PermissionsExt::from_mode(0o000)).unwrap();
        world.sleep(Duration::from_secs(7));
        assert_eq!(
            world.slots().list().unwrap(),
            ["b-job pid=unreadable age=7s note=- live"]
        );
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
    fn non_slots_leave_capacity_free() {
        let mut world = World::new();
        world.settings.max = 1;
        std::fs::create_dir(world.path("a-dir")).unwrap();
        std::os::unix::fs::symlink("/dev/null", world.path("a-device")).unwrap();
        world.add_slot("large-job", &"9".repeat(65537));
        assert_eq!(world.slots().list().unwrap(), Vec::<String>::new());
        assert_eq!(world.slots().count(), Ok(0));
        world.after(1, |world| world.end(JOB, 0));
        assert_eq!(take(&world, 0), Ok(0));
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
    fn cleanup_checks_birth_before_term_and_each_kill() {
        fn replace(w: &World) {
            w.add_process(JOB);
            w.set_start(JOB, Some("later"));
        }
        fn after_exit(w: &World) {
            w.end(JOB, 0);
            replace(w);
        }
        fn during_grace(w: &World) {
            w.ignore_term(JOB);
            w.report(Happening::Interrupted(Interrupt::Terminate));
            w.after(1, replace);
        }
        for scenario in [after_exit as fn(&World), during_grace] {
            let world = World::new();
            world.after(1, scenario);
            let _ = take(&world, 0).unwrap();
            assert!(world.processes_in_group(JOB));
            assert_eq!(world.slot("a-job").as_deref(), Some("500"));
        }
    }

    #[test]
    fn cleanup_checks_slot_file_and_saved_start() {
        fn new_slot(w: &World) {
            w.remove_slot("a-job");
            w.add_slot("a-job", "500");
        }
        fn new_birth(w: &World) {
            w.set_saved_start("a-job", "500", "new");
        }
        for replace in [new_slot as fn(&World), new_birth] {
            let world = World::new();
            world.after(1, move |w| {
                w.end(JOB, 0);
                replace(w);
            });
            assert_eq!(take(&world, 0), Ok(0));
            assert!(world.slot("a-job").is_some());
        }
    }

    #[test]
    fn surviving_group_retains_capacity() {
        let world = World::new();
        world.after(1, |w| {
            w.add_group_member(JOB, JOB + 1);
            w.refuse_signals(JOB + 1);
            w.end(JOB, 0);
        });
        assert_eq!(take(&world, 0), Ok(0));
        assert_eq!(world.slots().count(), Ok(1));
        assert_eq!(world.elapsed(), Duration::from_secs(12));
    }

    #[test]
    fn lost_lock_requires_fresh_admission() {
        let world = World::new();
        world.displace_on_start();
        world.after(1, |w| {
            assert!(!w.processes_in_group(JOB));
            assert!(w.slot("a-job").is_none());
            w.free_lock();
        });
        world.after(2, |w| w.end(JOB, 42));
        assert_eq!(take(&world, 4), Ok(42));
        assert_free(&world);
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
