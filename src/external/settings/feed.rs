use super::{Error, Result};
use rustix::process::{Pid, test_kill_process};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};

pub(crate) const COORDINATOR_REQUIRED: &str =
    "Changes not saved. Start the Coordinator, then press a.";

pub(super) fn monitor(dir: &Path) -> Result<()> {
    let path = dir.join("coordinator-feed.monitor");
    let age = path
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.elapsed().ok());
    let pid = fs::read_to_string(path)
        .ok()
        .and_then(|s| s.split_whitespace().nth(4)?.parse().ok())
        .filter(|&p| p > 0)
        .and_then(Pid::from_raw);
    if age.is_some_and(|a| a <= Duration::from_secs(180))
        && pid.is_some_and(|p| test_kill_process(p).is_ok())
    {
        return Ok(());
    }
    Err(Error(COORDINATOR_REQUIRED.into()))
}

pub(super) fn send(dir: &Path, keys: &[&str]) -> std::io::Result<()> {
    let open = |name: &str| {
        OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(dir.join(name))
    };
    let lock = open("coordinator-feed.lock")?;
    lock.try_lock()?;
    let now = jiff::Timestamp::now();
    let stamp = now.strftime("%Y-%m-%dT%H:%M:%S+0000");
    let line = format!(
        "{stamp} settings: SETTINGS APPLY {} (start)\n",
        keys.join(", ")
    );
    open("coordinator-feed.log")?.write_all(line.as_bytes())
}
