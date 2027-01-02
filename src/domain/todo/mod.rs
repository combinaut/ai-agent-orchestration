//! To-do and question rules shared with the terminal views.

mod answers;
pub(crate) mod editor;
pub(crate) mod follow;
mod follow_wrap;
pub(crate) mod item;
mod merge;
pub(crate) mod presence;
pub(crate) mod question;
mod reminders;
pub(crate) mod review;
mod status;
pub(crate) mod target;
mod view;

pub(crate) use super::json::truthy;
#[cfg(feature = "remote")]
pub(crate) use answers::CHOICE;
pub use answers::choices;
#[cfg(feature = "remote")]
pub(crate) use merge::age;
pub(crate) use merge::{Pending, State};
pub use reminders::remind_until;
pub(crate) use status::{Item, Scan, Source};
pub use view::{Hidden, Visibility, Wait};

#[derive(Debug, thiserror::Error)]
/// To-do operation failure.
pub enum Error {
    /// Invalid built-in expression.
    #[error("{0}")]
    Pattern(#[from] regex::Error),
    /// Invalid orchestration settings.
    #[error("{0}")]
    Config(String),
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
