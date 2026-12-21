mod merge;
mod status;
mod target;
pub(crate) use merge::{Pending, State};
pub(crate) use status::{Scan, Source};

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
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
