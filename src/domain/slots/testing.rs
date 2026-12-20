//! A machine in memory: its clock moves only when someone waits.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::Settings;
use super::{
    Clock, Entry, Happening, Identity, JobRunner, LockAttempt, Note, Occupant, ProcessId,
    Processes, Record, Request, SavedStart, Signal, SlotError, SlotFiles, SlotName, Slots,
};

type Action = Box<dyn FnOnce(&World)>;

struct Process {
    group: ProcessId,
    start: Option<String>,
    ignores_term: bool,
    refuses_signals: bool,
    ends_on_signal: bool,
}

struct File {
    content: String,
    is_link: bool,
    modified: SystemTime,
}

pub(crate) struct World {
    pub(crate) settings: Settings,
    now: Cell<Duration>,
    processes: RefCell<BTreeMap<ProcessId, Process>>,
    slots: RefCell<BTreeMap<String, File>>,
    notes: RefCell<BTreeMap<String, String>>,
    starts: RefCell<BTreeMap<String, SavedStart>>,
    events: RefCell<Vec<String>>,
    lock: Rc<Cell<bool>>,
    scheduled: RefCell<Vec<(Duration, Action)>>,
    on_signal: RefCell<Option<(Signal, Action)>>,
    happenings: RefCell<VecDeque<Happening>>,
    start_error: Cell<Option<io::ErrorKind>>,
    publish_fails: Cell<bool>,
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
        Self {
            settings: Settings {
                dir: "/slots".into(),
                max: 4,
                kill_grace: Duration::from_secs(10),
                long_run: Some(Duration::from_mins(30)),
            },
            now: Cell::default(),
            processes: RefCell::default(),
            slots: RefCell::default(),
            notes: RefCell::default(),
            starts: RefCell::default(),
            events: RefCell::default(),
            lock: Rc::default(),
            scheduled: RefCell::default(),
            on_signal: RefCell::default(),
            happenings: RefCell::default(),
            start_error: Cell::default(),
            publish_fails: Cell::default(),
            unreadable_starts: Cell::default(),
        }
    }

    pub(crate) fn slots(&self) -> Slots<'_, Self, Self, Self> {
        Slots {
            files: self,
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

    pub(crate) fn fail_publish(&self) {
        self.publish_fails.set(true);
    }

    pub(crate) fn hide_starts(&self) {
        self.unreadable_starts.set(true);
    }

    pub(crate) fn add_slot(&self, name: &str, content: &str) {
        self.add_file(name, content, false);
    }

    pub(crate) fn add_link(&self, name: &str, content: &str) {
        self.add_file(name, content, true);
    }

    fn add_file(&self, name: &str, content: &str, is_link: bool) {
        let file = File {
            content: content.into(),
            is_link,
            modified: Clock::now(self),
        };
        self.slots.borrow_mut().insert(name.into(), file);
    }

    pub(crate) fn remove_slot(&self, name: &str) {
        self.slots.borrow_mut().remove(name);
    }

    pub(crate) fn slot_names(&self) -> Vec<String> {
        self.slots.borrow().keys().cloned().collect()
    }

    pub(crate) fn slot(&self, name: &str) -> Option<String> {
        Some(self.slots.borrow().get(name)?.content.clone())
    }

    pub(crate) fn set_note(&self, name: &str, note: &str) {
        self.notes.borrow_mut().insert(name.into(), note.into());
    }

    pub(crate) fn note(&self, name: &str) -> Option<String> {
        self.notes.borrow().get(name).cloned()
    }

    pub(crate) fn set_saved_start(&self, name: &str, pid: &str, start: &str) {
        let saved = SavedStart {
            pid: pid.into(),
            start: start.into(),
        };
        self.starts.borrow_mut().insert(name.into(), saved);
    }

    pub(crate) fn start_of(&self, name: &str) -> Option<String> {
        Some(self.starts.borrow().get(name)?.start.clone())
    }

    pub(crate) fn events(&self) -> Vec<String> {
        self.events.borrow().clone()
    }

    pub(crate) fn hold_lock(&self) {
        self.lock.set(true);
    }

    pub(crate) fn free_lock(&self) {
        self.lock.set(false);
    }

    pub(crate) fn is_locked(&self) -> bool {
        self.lock.get()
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
        if signal == Signal::Terminate {
            let processes = self.processes.borrow();
            if processes.get(&id(pid)).is_none_or(|it| it.ignores_term) {
                return;
            }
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

    fn jitter(&self, _: u64) -> u64 {
        0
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
            self.deliver(pid, signal);
        }
    }
}

impl JobRunner for World {
    fn start(&self, _: &[OsString]) -> io::Result<ProcessId> {
        assert!(self.is_locked(), "a job starts under the lock");
        if let Some(kind) = self.start_error.get() {
            return Err(kind.into());
        }
        self.add_process(JOB);
        Ok(id(JOB))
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

pub(crate) struct HeldLock(Rc<Cell<bool>>);

impl Drop for HeldLock {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl SlotFiles for World {
    type Lock = HeldLock;

    fn exists(&self) -> bool {
        true
    }

    fn try_lock(
        &self,
        _: SystemTime,
        _: &impl Processes,
    ) -> Result<LockAttempt<HeldLock>, SlotError> {
        Ok(if self.lock.replace(true) {
            LockAttempt::Busy
        } else {
            LockAttempt::Acquired(HeldLock(Rc::clone(&self.lock)))
        })
    }

    fn entries(&self) -> Result<Vec<Entry>, SlotError> {
        let entry = |(name, file): (&String, &File)| {
            Some(Entry {
                name: name.into(),
                record: Record::parse(file.content.as_bytes())?,
                is_link: file.is_link,
                modified: file.modified,
                note: self.note(name),
            })
        };
        Ok(self.slots.borrow().iter().filter_map(entry).collect())
    }

    fn occupant(&self, name: &SlotName) -> Occupant {
        let entries = self.entries().unwrap();
        let mine = |entry: &Entry| entry.name == name.as_ref() as &OsStr;
        entries
            .into_iter()
            .find(mine)
            .map_or(Occupant::Nobody, Occupant::Slot)
    }

    fn remove(&self, name: &OsStr) -> Result<(), SlotError> {
        assert!(self.is_locked(), "a slot is removed under the lock");
        let name = name.to_str().unwrap();
        self.slots.borrow_mut().remove(name);
        self.notes.borrow_mut().remove(name);
        self.starts.borrow_mut().remove(name);
        Ok(())
    }

    fn publish(&self, name: &SlotName, pid: ProcessId) -> Result<(), SlotError> {
        assert!(self.is_locked(), "a slot is published under the lock");
        if self.publish_fails.get() {
            return Err(SlotError::CannotPublish(PathBuf::from("/slots/a-job")));
        }
        self.add_slot(&name.to_string(), &pid.to_string());
        Ok(())
    }

    fn save_note(&self, name: &SlotName, note: &Note) {
        self.set_note(&name.to_string(), &note.to_string());
    }

    fn save_start(&self, name: &SlotName, pid: ProcessId, start: &str) -> bool {
        self.set_saved_start(&name.to_string(), &pid.to_string(), start);
        true
    }

    fn saved_start(&self, name: &SlotName) -> Option<SavedStart> {
        self.starts.borrow().get(&name.to_string()).cloned()
    }

    fn append_event(&self, line: &str) {
        self.events.borrow_mut().push(line.trim_end().into());
    }
}
