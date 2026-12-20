//! What the slot rules need from the machine.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use super::{Entry, Note, ProcessId, SlotError, SlotName};

pub(crate) trait Clock {
    fn now(&self) -> SystemTime;
    fn sleep(&self, time: Duration);
    /// A random number below `limit`.
    fn jitter(&self, limit: u64) -> u64;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Terminate,
    Kill,
}

/// A process start time stays the same across exec; a reused pid gets a new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Identity {
    pub(crate) start: String,
    pub(crate) name: String,
}

pub(crate) trait Processes {
    fn own_id(&self) -> ProcessId;
    /// False only when no such process exists.
    fn is_live(&self, pid: ProcessId) -> bool;
    /// False only when the group has no process.
    fn is_group_live(&self, group: ProcessId) -> bool;
    fn identity(&self, pid: ProcessId) -> Option<Identity>;
    /// Returns whether the signal was sent.
    fn signal(&self, pid: ProcessId, signal: Signal) -> bool;
    fn signal_group(&self, group: ProcessId, signal: Signal);
}

/// A signal that asks `take` to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Interrupt {
    Hangup,
    Keyboard,
    Terminate,
}

impl Interrupt {
    pub(crate) fn exit_code(self) -> u8 {
        match self {
            Self::Hangup => 129,
            Self::Keyboard => 130,
            Self::Terminate => 143,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Happening {
    JobEnded(u8),
    Interrupted(Interrupt),
}

/// Starts the one job of a `take` and reports what happens to it.
pub(crate) trait JobRunner {
    /// The job leads its own process group.
    fn start(&self, command: &[OsString]) -> io::Result<ProcessId>;
    fn next(&self, limit: Duration) -> Option<Happening>;
}

pub(crate) enum LockAttempt<L> {
    Acquired(L),
    Busy,
    NotAFolder(PathBuf),
}

/// Who holds a slot name.
#[derive(Debug)]
pub(crate) enum Occupant {
    Nobody,
    Slot(Entry),
    DanglingLink,
    Unknown,
}

/// The start time `take` saved for a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SavedStart {
    pub(crate) pid: String,
    pub(crate) start: String,
}

pub(crate) trait SlotFiles {
    /// Dropping it releases the lock.
    type Lock;

    fn exists(&self) -> bool;
    fn try_lock(
        &self,
        now: SystemTime,
        processes: &impl Processes,
    ) -> Result<LockAttempt<Self::Lock>, SlotError>;
    /// Every readable record, sorted by name.
    fn entries(&self) -> Result<Vec<Entry>, SlotError>;
    fn occupant(&self, name: &SlotName) -> Occupant;
    /// Removes the slot with its note and start time.
    fn remove(&self, name: &OsStr) -> Result<(), SlotError>;
    fn publish(&self, name: &SlotName, pid: ProcessId) -> Result<(), SlotError>;
    fn save_note(&self, name: &SlotName, note: &Note);
    /// Returns whether the start time was saved.
    fn save_start(&self, name: &SlotName, pid: ProcessId, start: &str) -> bool;
    fn saved_start(&self, name: &SlotName) -> Option<SavedStart>;
    fn append_event(&self, line: &str);
}

impl Occupant {
    pub(crate) fn pid(&self) -> Option<ProcessId> {
        match self {
            Self::Slot(entry) => entry.record.pid,
            Self::Nobody | Self::DanglingLink | Self::Unknown => None,
        }
    }
}
