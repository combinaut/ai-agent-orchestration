//! A machine in memory: its clock moves only when someone waits.

use crate::external::files::SlotFolder;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tempfile::TempDir;

use super::Settings;
use super::{
    Clock, Happening, Identity, JobRunner, Note, ProcessId, Processes, Request, Signal, Slots,
};

type Action = Box<dyn FnOnce(&World)>;

struct Process {
    group: ProcessId,
    start: Option<String>,
    ignores_term: bool,
    refuses_signals: bool,
    ends_on_signal: bool,
}

pub(crate) struct World {
    pub(crate) settings: Settings,
    now: Cell<Duration>,
    processes: RefCell<BTreeMap<ProcessId, Process>>,
    dir: TempDir,
    files: SlotFolder,
    scheduled: RefCell<Vec<(Duration, Action)>>,
    on_signal: RefCell<Option<(Signal, Action)>>,
    happenings: RefCell<VecDeque<Happening>>,
    start_error: Cell<Option<io::ErrorKind>>,
    displace: Cell<bool>,
    unreadable_starts: Cell<bool>,
}

/// The pid of the job that `take` starts.
pub(crate) const JOB: u32 = 500;
const OWN: u32 = 400;
const LONGEST_TEST: Duration = Duration::from_hours(24);

pub(crate) fn id(pid: u32) -> ProcessId {
    ProcessId::new(pid).unwrap()
}

pub(crate) fn request(wait: u64) -> Request {
    Request {
        name: "a-job".parse().unwrap(),
        note: Note::new("unit tests"),
        wait: Duration::from_secs(wait),
        command: vec!["program".into()],
    }
}

impl World {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self {
            settings: Settings {
                dir: dir.path().to_owned(),
                max: 4,
                kill_grace: Duration::from_secs(10),
                long_run: Some(Duration::from_mins(30)),
            },
            now: Cell::default(),
            processes: RefCell::default(),
            files: SlotFolder::new(dir.path().to_owned()),
            dir,
            scheduled: RefCell::default(),
            on_signal: RefCell::default(),
            happenings: RefCell::default(),
            start_error: Cell::default(),
            displace: Cell::default(),
            unreadable_starts: Cell::default(),
        }
    }

    pub(crate) fn slots(&self) -> Slots<'_, Self, Self> {
        Slots {
            files: &self.files,
            processes: self,
            clock: self,
            settings: &self.settings,
        }
    }

    pub(crate) fn elapsed(&self) -> Duration {
        self.now.get()
    }

    /// Runs the action when the clock gets there.
    pub(crate) fn after(&self, seconds: u64, action: impl FnOnce(&Self) + 'static) {
        let time = self.now.get() + Duration::from_secs(seconds);
        self.scheduled.borrow_mut().push((time, Box::new(action)));
    }

    /// Runs the action once, when a process gets the signal.
    pub(crate) fn on_signal(&self, signal: Signal, action: impl FnOnce(&Self) + 'static) {
        self.on_signal.replace(Some((signal, Box::new(action))));
    }

    pub(crate) fn add_process(&self, pid: u32) {
        self.add_group_member(pid, pid);
    }

    pub(crate) fn add_group_member(&self, group: u32, pid: u32) {
        let process = Process {
            group: id(group),
            start: Some(format!("start-{pid}")),
            ignores_term: false,
            refuses_signals: false,
            ends_on_signal: false,
        };
        self.processes.borrow_mut().insert(id(pid), process);
    }

    pub(crate) fn ignore_term(&self, pid: u32) {
        self.change(pid, |process| process.ignores_term = true);
    }

    pub(crate) fn refuse_signals(&self, pid: u32) {
        self.change(pid, |process| process.refuses_signals = true);
    }

    /// The process ends just before a signal reaches it.
    pub(crate) fn end_on_signal(&self, pid: u32) {
        self.change(pid, |process| process.ends_on_signal = true);
    }

    pub(crate) fn processes_in_group(&self, group: u32) -> bool {
        self.is_group_live(id(group))
    }

    pub(crate) fn set_start(&self, pid: u32, start: Option<&str>) {
        self.change(pid, |process| process.start = start.map(Into::into));
    }

    fn change(&self, pid: u32, change: impl FnOnce(&mut Process)) {
        change(self.processes.borrow_mut().get_mut(&id(pid)).unwrap());
    }

    pub(crate) fn end(&self, pid: u32, code: u8) {
        let ended = self.processes.borrow_mut().remove(&id(pid));
        if ended.is_some() && pid == JOB {
            self.report(Happening::JobEnded(code));
        }
    }

    pub(crate) fn report(&self, happening: Happening) {
        self.happenings.borrow_mut().push_back(happening);
    }

    pub(crate) fn fail_start(&self, kind: io::ErrorKind) {
        self.start_error.set(Some(kind));
    }

    pub(crate) fn displace_on_start(&self) {
        self.displace.set(true);
    }

    pub(crate) fn fail_publish(&self) {
        fs::create_dir(self.path(&format!(".slot.{}", std::process::id()))).unwrap();
    }

    pub(crate) fn hide_starts(&self) {
        self.unreadable_starts.set(true);
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub(crate) fn add_slot(&self, name: &str, content: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        fs::File::open(path)
            .unwrap()
            .set_modified(self.now())
            .unwrap();
    }

    pub(crate) fn add_link(&self, name: &str, content: &str) {
        let target = format!(".{name}");
        self.add_slot(&target, content);
        std::os::unix::fs::symlink(target, self.path(name)).unwrap();
    }

    pub(crate) fn remove_slot(&self, name: &str) {
        fs::remove_file(self.path(name)).unwrap();
    }

    pub(crate) fn slot_names(&self) -> Vec<String> {
        self.files
            .entries()
            .unwrap()
            .into_iter()
            .map(|it| it.name.into_string().unwrap())
            .collect()
    }

    pub(crate) fn slot(&self, name: &str) -> Option<String> {
        Some(fs::read_to_string(self.path(name)).ok()?.trim_end().into())
    }

    pub(crate) fn set_note(&self, name: &str, note: &str) {
        self.add_slot(&format!(".notes/{name}"), note);
    }
    pub(crate) fn note(&self, name: &str) -> Option<String> {
        self.slot(&format!(".notes/{name}"))
    }
    pub(crate) fn set_saved_start(&self, name: &str, pid: &str, start: &str) {
        self.add_slot(&format!(".ids/{name}"), &format!("{pid} {start}"));
    }
    pub(crate) fn start_of(&self, name: &str) -> Option<String> {
        Some(self.files.saved_start(&name.parse().unwrap())?.start)
    }

    pub(crate) fn events(&self) -> Vec<String> {
        self.slot(".events")
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn hold_lock(&self) {
        self.add_slot(".lock/pid", &OWN.to_string());
        self.add_process(OWN);
    }
    pub(crate) fn free_lock(&self) {
        fs::remove_dir_all(self.path(".lock")).unwrap();
    }
    pub(crate) fn is_locked(&self) -> bool {
        self.path(".lock").exists()
    }

    /// Moves to the next scheduled action within the limit, or to the limit.
    fn step(&self, limit: Duration) {
        assert!(self.now.get() < LONGEST_TEST, "nothing ends this wait");
        let due = {
            let mut scheduled = self.scheduled.borrow_mut();
            scheduled.sort_by_key(|(time, _)| *time);
            let is_due = scheduled.first().is_some_and(|(time, _)| *time <= limit);
            is_due.then(|| scheduled.remove(0))
        };
        match due {
            Some((time, action)) => {
                self.now.set(time.max(self.now.get()));
                action(self);
            }
            None => self.now.set(limit),
        }
    }

    fn deliver(&self, pid: ProcessId, signal: Signal) {
        let pid = u32::try_from(pid.get()).unwrap();
        let action = self.on_signal.borrow_mut().take_if(|it| it.0 == signal);
        if let Some((_, action)) = action {
            action(self);
        }
        if signal == Signal::Terminate
            && self
                .processes
                .borrow()
                .get(&id(pid))
                .is_none_or(|it| it.ignores_term)
        {
            return;
        }
        self.end(pid, if signal == Signal::Kill { 137 } else { 143 });
    }
}

impl Clock for World {
    fn now(&self) -> SystemTime {
        UNIX_EPOCH + self.now.get()
    }

    fn sleep(&self, time: Duration) {
        let limit = self.now.get() + time;
        while self.now.get() < limit {
            self.step(limit);
        }
    }

    fn jitter(&self, limit: u64) -> u64 {
        limit / 2
    }
}

impl Processes for World {
    fn own_id(&self) -> ProcessId {
        id(OWN)
    }

    fn is_live(&self, pid: ProcessId) -> bool {
        self.processes.borrow().contains_key(&pid)
    }

    fn is_group_live(&self, group: ProcessId) -> bool {
        self.processes.borrow().values().any(|it| it.group == group)
    }

    fn identity(&self, pid: ProcessId) -> Option<Identity> {
        let start = self.processes.borrow().get(&pid)?.start.clone()?;
        (!self.unreadable_starts.get()).then(|| Identity {
            start,
            name: "program".into(),
        })
    }

    fn signal(&self, pid: ProcessId, signal: Signal) -> bool {
        if self
            .processes
            .borrow()
            .get(&pid)
            .is_some_and(|it| it.ends_on_signal)
        {
            self.processes.borrow_mut().remove(&pid);
        }
        let refuses = |it: &Process| it.refuses_signals;
        if self.processes.borrow().get(&pid).is_none_or(refuses) {
            return false;
        }
        self.deliver(pid, signal);
        true
    }

    fn signal_group(&self, group: ProcessId, signal: Signal) {
        let members: Vec<_> = {
            let processes = self.processes.borrow();
            let in_group = processes.iter().filter(|(_, it)| it.group == group);
            in_group.map(|(pid, _)| *pid).collect()
        };
        for pid in members {
            self.signal(pid, signal);
        }
    }
}

impl JobRunner for World {
    type Gate = ();
    fn start(&self, _: &[OsString]) -> io::Result<(ProcessId, ())> {
        assert!(self.is_locked(), "a job starts under the lock");
        if let Some(kind) = self.start_error.get() {
            return Err(kind.into());
        }
        if self.displace.take() {
            self.free_lock();
            self.hold_lock();
        }
        self.add_process(JOB);
        Ok((id(JOB), ()))
    }

    fn cancel(&self, (): ()) -> io::Result<()> {
        self.processes.borrow_mut().remove(&id(JOB));
        Ok(())
    }

    fn permit(&self, (): ()) -> io::Result<()> {
        assert_eq!(self.slot("a-job").as_deref(), Some("500"));
        assert!(self.is_locked());
        Ok(())
    }

    fn next(&self, limit: Duration) -> Option<Happening> {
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
