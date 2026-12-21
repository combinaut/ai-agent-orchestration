use super::Paths;
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const CHECK_WAIT: Duration = Duration::from_secs(super::CHECK_SECONDS * 2 + 1);

pub(super) fn folder() -> io::Result<PathBuf> {
    let paths = Paths::from_env().map_err(io::Error::other)?;
    let dir = paths.orch.root().join("state");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub(super) fn try_lock(dir: &Path, name: &str) -> io::Result<File> {
    let file = File::options()
        .create(true)
        .append(true)
        .open(dir.join(name))?;
    file.try_lock().map_err(io::Error::from)?;
    Ok(file)
}

pub(super) fn apply(dir: &Path) -> io::Result<File> {
    try_lock(dir, "update.lock").map_err(busy)
}

pub(super) fn check(dir: &Path) -> io::Result<File> {
    let check = try_lock(dir, "update-check.lock")?;
    try_lock(dir, "update.lock")?;
    Ok(check)
}

pub(super) fn wait_for_check(dir: &Path) -> io::Result<File> {
    let start = Instant::now();
    loop {
        match try_lock(dir, "update-check.lock") {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && start.elapsed() < CHECK_WAIT => {
                thread::sleep(Duration::from_millis(20));
            }
            result => return result.map_err(busy),
        }
    }
}

pub(super) fn busy(err: io::Error) -> io::Error {
    if err.kind() == io::ErrorKind::WouldBlock {
        return io::Error::new(io::ErrorKind::WouldBlock, "An update is already running.");
    }
    err
}
