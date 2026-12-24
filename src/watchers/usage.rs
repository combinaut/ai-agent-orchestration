use super::{Paths, Result, values};
use std::time::{Duration, Instant};

pub(super) fn scan(paths: &Paths) -> Result<()> {
    if values()?["ORCH_HERDR_USAGE_AUTO_REFRESH"] == "0" {
        return Ok(());
    }
    refresh(paths)
}

pub(super) fn refresh(paths: &Paths) -> Result<()> {
    let start = Instant::now();
    let stop = || start.elapsed() >= Duration::from_secs(30);
    crate::external::usage::refresh(&paths.claude, &stop, false, None)?;
    if stop() {
        return Err(super::Error::Invalid(
            "usage refresh deadline exceeded".into(),
        ));
    }
    Ok(())
}
