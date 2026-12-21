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
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Version(pub(super) u32, pub(super) u32, pub(super) u32);

impl std::str::FromStr for Version {
    type Err = ();
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let version = text
            .split_whitespace()
            .find(|s| s.contains('.'))
            .ok_or(())?;
        let mut parts = version.trim_start_matches('v').split('.');
        let major = parts.next().ok_or(())?.parse().map_err(|_| ())?;
        let minor = parts.next().ok_or(())?.parse().map_err(|_| ())?;
        let patch = parts
            .next()
            .and_then(|p| p.parse().ok())
            .unwrap_or_default();
        Ok(Self(major, minor, patch))
    }
}
