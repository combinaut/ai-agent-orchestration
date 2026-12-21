use super::super::{Error, PathBuf, child};
use std::ffi::OsStr;

pub(super) fn succeeds(tool: impl AsRef<OsStr>, args: &[&str]) -> Result<bool, Error> {
    Ok(child::run(tool, |command| command.args(args))?
        .status
        .success())
}

pub(super) fn executable(name: &str) -> Option<PathBuf> {
    which::which(name).ok()
}
