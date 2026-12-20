use std::path::PathBuf;

use thiserror::Error;

/// Why a slot command failed. The text is the whole message for stderr.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum SlotError {
    #[error("heavy-slot: {0} must be a {1} integer")]
    InvalidSetting(&'static str, &'static str),
    #[error("heavy-slot: cannot load {}: {problem}", path.display())]
    Settings { path: PathBuf, problem: String },
    #[error("heavy-slot: cannot read {}: {problem}", path.display())]
    Unreadable { path: PathBuf, problem: String },
}

impl SlotError {
    pub(crate) fn exit_code(&self) -> u8 {
        match self {
            Self::InvalidSetting(..) => 64,
            Self::Unreadable { .. } => 73,
            Self::Settings { .. } => 78,
        }
    }
}
