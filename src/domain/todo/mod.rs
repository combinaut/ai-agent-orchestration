//! To-do and question rules shared with the terminal views.

mod answers;
pub(crate) mod editor;
pub(crate) mod follow;
mod links;
mod merge;
mod question;
pub use question::{Action, Panes, Request};
mod reminders;
mod status;
mod target;
mod view;

pub use answers::{Answer, Decision, Submission, choices, digit_answer, question_text};
pub use links::{Checked, LinkAction, Lookups, Resolution};
pub(crate) use merge::{Pending, State, truthy};
pub use reminders::{Reminder, Snapshot, remind_until};
pub(crate) use status::{Scan, Source};
pub use view::{Hidden, Visibility, Wait, waits};

#[derive(Debug, thiserror::Error)]
/// To-do operation failure.
pub enum Error {
    /// Invalid built-in expression.
    #[error("{0}")]
    Pattern(#[from] regex::Error),
    #[error("usage: ask-user-question <slug> <file> | close <slug> | hide <slug>")]
    /// Invalid arguments.
    Usage,
    #[error("invalid question slug: {0}")]
    /// Invalid question identifier.
    Slug(String),
    /// The pane inventory has no anchor.
    #[error("to-do pane not found")]
    Anchor,
    /// The question screen and pane lifecycle are unavailable.
    #[error("ask-user-question: question screen and pane closing are not available yet")]
    Unavailable,
    /// Invalid orchestration settings.
    #[error("Cannot load orchestration configuration")]
    Config,
    /// File or terminal error.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    /// Invalid state.
    Json(#[from] serde_json::Error),
}

impl Error {
    pub(crate) fn code(&self) -> u8 {
        match self {
            Self::Unavailable | Self::Usage | Self::Slug(_) => 64,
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

pub(crate) fn check_patterns() -> Result<(), Error> {
    for pattern in [
        &answers::CHOICE,
        &target::LINK,
        &target::MARKER,
        &view::AGE,
        &follow::NONPRINTING,
    ] {
        pattern.as_ref().map_err(Clone::clone)?;
    }
    Ok(())
}
