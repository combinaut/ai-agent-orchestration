use super::folder::Folder;
use rustix::{
    fs::{FlockOperation, fcntl_lock},
    io::Errno,
    process::{Flock, FlockType, Pid, Signal, fcntl_getlk, kill_process},
};
use std::{
    fs::File,
    io,
    thread::sleep,
    time::{Duration, Instant},
};

const LOCK: &str = "instance.lock";
const END_WAIT: Duration = Duration::from_secs(3);

/// The lock of the one running server. The kernel frees it when the process ends.
pub(super) struct Instance(#[expect(dead_code, reason = "keeps the lock")] File);

impl Instance {
    /// Returns `None` while another server runs.
    pub(super) fn take(folder: &Folder) -> io::Result<Option<Self>> {
        let file = folder.open_or_create(LOCK)?;
        match fcntl_lock(&file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => {
                super::commands::recover_lock_out(folder)?;
                Ok(Some(Self(file)))
            }
            Err(Errno::AGAIN | Errno::ACCESS) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Off {
    Already,
    Stopped,
    /// The server did not answer and was killed.
    Killed,
}

/// The process that holds the lock, as the kernel names it.
fn holder(file: &File) -> io::Result<Option<Pid>> {
    let Some(lock) = fcntl_getlk(file, &Flock::from(FlockType::WriteLock))? else {
        return Ok(None);
    };
    let unknown = || io::Error::other("the process that runs the server is unknown");
    lock.pid.map(Some).ok_or_else(unknown)
}

pub(super) fn running(folder: &Folder) -> io::Result<bool> {
    Ok(holder(&folder.open_or_create(LOCK)?)?.is_some())
}

fn is_free_soon(file: &File, wait: Duration) -> io::Result<bool> {
    let until = Instant::now() + wait;
    while holder(file)?.is_some() {
        if Instant::now() >= until {
            return Ok(false);
        }
        sleep(Duration::from_millis(20));
    }
    Ok(true)
}

/// Success means that no server holds the lock.
pub(super) fn end(folder: &Folder) -> io::Result<Off> {
    let file = folder.open_or_create(LOCK)?;
    let mut off = Off::Already;
    for (signal, done) in [(Signal::TERM, Off::Stopped), (Signal::KILL, Off::Killed)] {
        let Some(pid) = holder(&file)? else {
            return Ok(off);
        };
        match kill_process(pid, signal) {
            Ok(()) | Err(Errno::SRCH) => off = done,
            Err(e) => return Err(e.into()),
        }
        let wait = if signal == Signal::TERM && folder.path(super::route::FILE).exists() {
            Duration::from_secs(12)
        } else {
            END_WAIT
        };
        if is_free_soon(&file, wait)? {
            return Ok(off);
        }
    }
    Err(io::Error::other("the server still runs"))
}
