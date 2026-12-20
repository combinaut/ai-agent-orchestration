//! What the slot rules need from the machine.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use super::{Entry, PidField, ProcessId, SlotError};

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
    type Gate;
    fn start(&self, command: &[OsString]) -> io::Result<(ProcessId, Self::Gate)>;
    fn cancel(&self, gate: Self::Gate) -> io::Result<()>;
    fn permit(&self, gate: Self::Gate) -> io::Result<()>;
    fn next(&self, limit: Duration) -> Option<Happening>;

    fn pause(&self, time: Duration) -> Result<(), SlotError> {
        match self.next(time) {
            Some(Happening::Interrupted(interrupt)) => Err(SlotError::Interrupted(interrupt)),
            Some(Happening::JobEnded(_)) | None => Ok(()),
        }
    }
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
    pub(crate) pid: PidField,
    pub(crate) start: String,
}

impl std::str::FromStr for SavedStart {
    type Err = ();
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut words = text.split_whitespace();
        Ok(Self {
            pid: words.next().ok_or(())?.into(),
            start: words.next().ok_or(())?.to_owned(),
        })
    }
}

impl Occupant {
    pub(crate) fn pid(&self) -> Option<ProcessId> {
        match self {
            Self::Slot(Entry::Readable { record, .. }) => record.pid,
            Self::Slot(Entry::Unreadable) | Self::Nobody | Self::DanglingLink | Self::Unknown => {
                None
            }
        }
    }
}
