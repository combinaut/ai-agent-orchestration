use super::Paths;
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

pub(super) const TAP_WAIT: Duration = Duration::from_secs(super::CHECK_SECONDS + 1);
pub(super) const CHECK_WAIT: Duration =
    Duration::from_secs(super::CHECK_SECONDS * 5 + 1).saturating_add(TAP_WAIT);

pub(super) fn folder() -> io::Result<PathBuf> {
    let paths = Paths::from_env().map_err(io::Error::other)?;
    let dir = paths.orch.root().join("state");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

const POLL: Duration = Duration::from_millis(20);
const CHECK: &str = "update-check.lock";
const APPLY: &str = "update.lock";

fn open(dir: &Path, name: &str) -> io::Result<File> {
    File::options()
        .create(true)
        .append(true)
        .open(dir.join(name))
}

fn try_lock(dir: &Path, name: &str) -> io::Result<Option<File>> {
    let file = open(dir, name)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn probe_apply(dir: &Path) -> io::Result<()> {
    open(dir, APPLY)?
        .try_lock_shared()
        .map_err(io::Error::from)
        .map_err(busy)
}

pub(super) fn apply(dir: &Path) -> io::Result<File> {
    wait(POLL, || try_apply(dir))
}

fn try_apply(dir: &Path) -> io::Result<Option<File>> {
    let lock = try_lock(dir, APPLY)?;
    if lock.is_none() {
        probe_apply(dir)?;
    }
    Ok(lock)
}

pub(super) fn check(dir: &Path) -> io::Result<File> {
    check_with_wait(dir, CHECK_WAIT)
}

pub(super) fn check_with_wait(dir: &Path, timeout: Duration) -> io::Result<File> {
    wait(timeout, || try_check(dir))
}

fn try_check(dir: &Path) -> io::Result<Option<File>> {
    let lock = try_lock(dir, CHECK)?;
    probe_apply(dir)?;
    Ok(lock)
}

pub(super) fn wait_for_check(dir: &Path) -> io::Result<File> {
    wait(CHECK_WAIT, || try_lock(dir, CHECK))
}

pub(super) fn fetch(dir: &Path, timeout: Duration) -> io::Result<File> {
    wait(timeout, || {
        let lock = try_lock(dir, "update-fetch.lock")?;
        if lock.is_none() && !timeout.is_zero() {
            probe_apply(&folder()?)?;
        }
        Ok(lock)
    })
}

pub(super) fn tap(dir: &Path) -> io::Result<File> {
    wait(TAP_WAIT, || try_lock(dir, "update-tap.lock"))
}

fn wait(
    timeout: Duration,
    mut acquire: impl FnMut() -> io::Result<Option<File>>,
) -> io::Result<File> {
    let start = Instant::now();
    loop {
        if let Some(file) = acquire()? {
            return Ok(file);
        }
        if start.elapsed() >= timeout {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "An update check is still running.",
            ));
        }
        thread::sleep(POLL);
    }
}

fn busy(err: io::Error) -> io::Error {
    if err.kind() == io::ErrorKind::WouldBlock {
        return io::Error::new(io::ErrorKind::WouldBlock, "An update is already running.");
    }
    err
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_after_check_releases() {
        let dir = tempfile::tempdir().unwrap();
        let mut held = Some(check(dir.path()).unwrap());
        let lock = wait(CHECK_WAIT, || {
            let attempt = try_check(dir.path())?;
            drop(held.take());
            Ok(attempt)
        })
        .unwrap();
        assert!(try_lock(dir.path(), CHECK).unwrap().is_none());
        drop(lock);
    }

    #[test]
    fn apply_interrupts_a_waiting_check() {
        let dir = tempfile::tempdir().unwrap();
        let _check = check(dir.path()).unwrap();
        let mut applying = None;
        let error = wait(Duration::from_secs(5), || {
            let attempt = try_check(dir.path())?;
            if applying.is_none() {
                applying = Some(apply(dir.path())?);
            }
            Ok(attempt)
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "An update is already running.");
    }

    #[test]
    fn expired_check_reports_check_contention() {
        let dir = tempfile::tempdir().unwrap();
        let _held = check(dir.path()).unwrap();
        let error = check_with_wait(dir.path(), Duration::ZERO).unwrap_err();
        assert_eq!(error.to_string(), "An update check is still running.");
    }

    #[test]
    fn apply_retries_after_a_shared_probe() {
        let dir = tempfile::tempdir().unwrap();
        let mut probe = Some(open(dir.path(), APPLY).unwrap());
        probe.as_ref().unwrap().try_lock_shared().unwrap();
        let lock = wait(Duration::from_secs(5), || {
            let attempt = try_apply(dir.path())?;
            drop(probe.take());
            Ok(attempt)
        })
        .unwrap();
        assert!(probe_apply(dir.path()).is_err());
        drop(lock);
    }

    #[test]
    fn shared_probes_can_overlap() {
        let dir = tempfile::tempdir().unwrap();
        let probe = open(dir.path(), APPLY).unwrap();
        probe.try_lock_shared().unwrap();
        let _check = check(dir.path()).unwrap();
    }
}
