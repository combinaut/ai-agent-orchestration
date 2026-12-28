//! A machine in memory: its clock moves only when someone waits.

mod clock;
mod job_runner;
mod processes;
mod slot_files;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::time::Duration;
use tempfile::TempDir;

use super::{Happening, Note, ProcessId, Request, Settings, Signal, Slots};
use crate::external::files::SlotFolder;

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
    first_job_wait: Cell<Option<Duration>>,
    start_error: Cell<Option<io::ErrorKind>>,
    on_probe: Cell<Option<fn(&Self)>>,
    on_permit: Cell<Option<fn(&Self)>>,
    on_start: Cell<Option<fn(&Self)>>,
    unreadable_starts: Cell<bool>,
}

/// The pid of the job that `take` starts.
pub(crate) const JOB: u32 = 500;
const OWN: u32 = 400;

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
            first_job_wait: Cell::default(),
            start_error: Cell::default(),
            on_probe: Cell::default(),
            on_permit: Cell::default(),
            on_start: Cell::default(),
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

    pub(crate) fn hide_starts(&self) {
        self.unreadable_starts.set(true);
    }
}
impl World {
    pub(crate) fn on_probe(&self, action: fn(&Self)) {
        self.on_probe.set(Some(action));
    }
    pub(crate) fn on_permit(&self, action: fn(&Self)) {
        self.on_permit.set(Some(action));
    }
}
