use std::path::PathBuf;

use thiserror::Error;

use super::{Interrupt, ProcessId, SlotName};

const USAGE: &str = "usage: heavy-slot {count|list|prune|stop <name>|take <architect>-<job> [--wait-max seconds] [--note text] -- <command> [args...]}
       take exits 73 when the slot directory is not writable";

/// Why a slot command failed. The text is the whole message for stderr.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum SlotError {
    #[error("{USAGE}")]
    Usage,
    #[error(
        "heavy-slot: name must be <architect>-<job> using ASCII letters, digits, _, . and - only. No leading dot or hyphen, no trailing hyphen."
    )]
    InvalidName,
    #[error("heavy-slot: --wait-max must be a non-negative number of seconds")]
    InvalidWait,
    #[error("heavy-slot: {0} must be a {1} integer")]
    InvalidSetting(&'static str, &'static str),
    #[error("heavy-slot: cannot load {}: {problem}", path.display())]
    Settings { path: PathBuf, problem: String },
    #[error("heavy-slot: cannot write {} (sandbox?); run this command escalated", .0.display())]
    CannotWrite(PathBuf),
    #[error("heavy-slot: {} requires a filesystem that supports atomic no-replace rename", .0.display())]
    UnsupportedRename(PathBuf),
    #[error("heavy-slot: cannot read {}: {problem}", path.display())]
    CannotRead { path: PathBuf, problem: String },
    #[error("heavy-slot: not a directory: {}", .0.display())]
    NotAFolder(PathBuf),
    #[error("heavy-slot: the lock in {} stayed held", .0.display())]
    LockHeld(PathBuf),
    #[error("NEED SLOT: {name} waited {waited}s for one of {max} heavy slots")]
    NeedSlot {
        name: SlotName,
        waited: u64,
        max: usize,
    },
    #[error("heavy-slot: slot {name} is already live (pid {pid})")]
    AlreadyLive { name: SlotName, pid: String },
    #[error("heavy-slot: slot {name} already exists at {}", path.display())]
    AlreadyExists { name: SlotName, path: PathBuf },
    #[error("heavy-slot: cannot write {}", .0.display())]
    CannotPublish(PathBuf),
    #[error("heavy-slot: cannot run {command}: {problem}")]
    CannotRun {
        command: String,
        problem: String,
        code: u8,
    },
    #[error("heavy-slot: stopped by a signal before the job ran")]
    Interrupted(Interrupt),
    #[error("heavy-slot: cannot watch for signals: {0}")]
    CannotWatch(String),
    #[error("heavy-slot: no slot named {0}")]
    NoSuchSlot(SlotName),
    #[error("heavy-slot: stop {name}: refused: {reason}; nothing signalled")]
    StopRefused { name: SlotName, reason: String },
    #[error("heavy-slot: stop {name}: no KILL: the slot no longer matches pid {pid}")]
    KillWithheld { name: SlotName, pid: ProcessId },
    #[error(
        "heavy-slot: stop {name}: slot file still holds pid {pid}; check heavy-slot list and process group {pid}"
    )]
    StillHeld { name: SlotName, pid: ProcessId },
}

impl SlotError {
    pub(crate) fn exit_code(&self) -> u8 {
        match self {
            Self::StillHeld { .. } | Self::CannotWatch(_) => 1,
            Self::Usage
            | Self::InvalidName
            | Self::InvalidWait
            | Self::InvalidSetting(..)
            | Self::CannotPublish(_)
            | Self::NoSuchSlot(_) => 64,
            Self::AlreadyLive { .. }
            | Self::AlreadyExists { .. }
            | Self::StopRefused { .. }
            | Self::KillWithheld { .. } => 65,
            Self::UnsupportedRename(_)
            | Self::CannotWrite(_)
            | Self::CannotRead { .. }
            | Self::NotAFolder(_) => 73,
            Self::NeedSlot { .. } | Self::LockHeld(_) => 75,
            Self::Settings { .. } => 78,
            Self::CannotRun { code, .. } => *code,
            Self::Interrupted(interrupt) => interrupt.exit_code(),
        }
    }
}
