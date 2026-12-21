//! To-do and question rules shared with the terminal views.
mod view;
pub use view::{Hidden, Visibility, Wait, waits};
mod answers;
mod reminders;
pub use answers::{Answer, Decision, Submission, choices, digit_answer, question_text};
pub use reminders::{Reminder, Snapshot, remind_until};
pub(crate) mod question;
use std::path::PathBuf;
mod merge;
mod status;
mod target;
pub(crate) use merge::{Pending, State};
pub(crate) use status::{Scan, Source};

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("usage: ask-user-question <slug> <file> | close <slug> | hide <slug>")]
    Usage,
    #[error("invalid question slug: {0}")]
    Slug(String),
    #[error("question is not a regular file: {0}")]
    Missing(PathBuf),
    #[error("question file must be {0}")]
    Canonical(PathBuf),
    #[error("question pane already open: {0}")]
    Duplicate(String),
    #[error("to-do pane not found")]
    Anchor,
    #[error("cannot close pane {0}")]
    Close(String),
    #[error("")]
    Child,
    #[error("Cannot load orchestration configuration")]
    Config,
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
}

impl Error {
    pub(crate) fn code(&self) -> u8 {
        match self {
            Self::Usage | Self::Slug(_) => 64,
            Self::Missing(_) | Self::Canonical(_) => 66,
            Self::Duplicate(_) => 73,
            Self::Anchor => 69,
            Self::Io(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                73
            }
            _ => 1,
        }
    }
}
#[cfg(test)]
mod tests;
