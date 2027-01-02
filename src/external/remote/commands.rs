//! What the owner does on the machine, with or without a running server.
use super::{
    background,
    devices::{DeviceFile, Error, Listed},
    folder::Folder,
    instance::{self, Off},
    kept,
    log::{Log, MAX_PAGES},
};
use crate::domain::remote::{DeviceId, DeviceName, Event};
use std::{fs::File, io, path::PathBuf, sync::Arc};

pub(crate) fn devices(state: PathBuf) -> Result<Vec<Listed>, Error> {
    let devices = DeviceFile::of_any_host(Folder::open(state)?).load()?;
    Ok(devices.iter().map(Listed::from).collect())
}

/// A log that cannot be written does not stop a lock-out.
pub(crate) fn lock_out(state: PathBuf, name: &DeviceName) -> Result<(), Error> {
    LockOut::begin(Folder::open(state)?, name)?.finish()
}

const PENDING: &str = "lock-out.json";

pub(super) fn pending_lock_out(folder: &Folder) -> Result<Option<DeviceId>, super::log::Error> {
    let failed = |e| super::log::Error::Pending(folder.path(PENDING), e);
    let saved = folder.read(PENDING, 64).map_err(failed)?;
    saved
        .map(|bytes| serde_json::from_slice(&bytes).map_err(|e| failed(e.into())))
        .transpose()
}

pub(super) struct LockOut {
    folder: Folder,
    _lock: File,
}

impl LockOut {
    fn take(folder: Folder) -> Result<Self, Error> {
        let lock = folder.open_or_create("lock-out.lock")?;
        lock.try_lock().map_err(|_| Error::Busy)?;
        Ok(Self {
            folder,
            _lock: lock,
        })
    }

    pub(super) fn begin(folder: Folder, name: &DeviceName) -> Result<Self, Error> {
        let change = Self::take(folder)?;
        change.finish()?;
        if change.folder.identity(PENDING)?.is_some() {
            return Err(Error::Busy);
        }
        let id = DeviceFile::of_any_host(change.folder.clone()).find(name)?;
        change
            .folder
            .replace(PENDING, &serde_json::to_vec(&id).map_err(io::Error::from)?)?;
        Ok(change)
    }

    pub(super) fn finish(&self) -> Result<(), Error> {
        let Some(id) = pending_lock_out(&self.folder)? else {
            return Ok(());
        };
        DeviceFile::of_any_host(self.folder.clone()).remove(id)?;
        let log = Log::new(self.folder.clone(), MAX_PAGES);
        if log.write(Event::LockedOut(id)).is_err()
            && let Err(error) = log.defer_cancellation(id)
        {
            eprintln!("orch: device locked out, message cancellation pending ({error})");
            return Ok(());
        }
        crate::external::publish::remove_if_exists(&self.folder.path(PENDING))?;
        Ok(())
    }
}

pub(super) fn recover_lock_out(folder: &Folder) -> io::Result<()> {
    if folder.identity(PENDING)?.is_some() {
        LockOut::take(folder.clone())
            .and_then(|change| change.finish())
            .map_err(io::Error::other)?;
    }
    Ok(())
}

pub(crate) fn off(state: PathBuf) -> io::Result<Off> {
    SwitchOff::begin(Folder::open(state)?)?.finish()
}

pub(super) struct SwitchOff {
    folder: Folder,
    _lock: File,
}

impl SwitchOff {
    pub(super) fn begin(folder: Folder) -> io::Result<Self> {
        let lock = background::control(&folder)?;
        background::disable(&folder)?;
        Ok(Self {
            folder,
            _lock: lock,
        })
    }

    pub(super) fn finish(self) -> io::Result<Off> {
        finish_off(&self.folder)
    }
}

pub(super) fn finish_off(folder: &Folder) -> io::Result<Off> {
    let off = instance::end(folder)?;
    kept::forget(folder)?;
    let disabled = background::unregister(folder);
    if off == Off::Killed {
        Arc::new(Log::new(folder.clone(), MAX_PAGES)).write_stopped();
    }
    if let Some(_instance) = instance::Instance::take(folder)? {
        super::route::recover(folder, &super::tailscale::control::Serve)?;
    }
    if folder.identity("log.db")?.is_some()
        && let Err(error) = Log::new(folder.clone(), MAX_PAGES).cancel_all()
    {
        eprintln!("orch: could not cancel pending messages from devices: {error}");
    }
    if disabled? && off == Off::Already {
        return Ok(Off::Stopped);
    }
    Ok(off)
}

pub(crate) fn take(state: PathBuf, id: &str) -> io::Result<Option<String>> {
    if !crate::domain::remote::message::valid_id(id) {
        return Ok(None);
    }
    let caller = session();
    Log::new(Folder::open(state)?, MAX_PAGES)
        .take(id, caller.as_deref(), super::clock::seconds())
        .map_err(io::Error::other)
}

fn session() -> Option<String> {
    let claude = std::env::var("CLAUDE_CODE_SESSION_ID").ok();
    let codex = std::env::var("CODEX_THREAD_ID").ok();
    if claude.is_some() && codex.is_some() && !inside_claude() {
        return codex;
    }
    claude.or(codex)
}

fn inside_claude() -> bool {
    let Some(target) = std::env::var("CLAUDE_PID")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|p| *p > 1)
    else {
        return false;
    };
    let mut pid = rustix::process::Pid::as_raw(rustix::process::getppid()).unsigned_abs();
    for _ in 0..8 {
        if pid == target {
            return true;
        }
        let Some(parent) = shell_parent(pid) else {
            return false;
        };
        pid = parent;
    }
    false
}

#[cfg(target_os = "macos")]
fn shell_parent(pid: u32) -> Option<u32> {
    use proc_pidinfo::{Pid, ProcBSDInfo, proc_pidinfo};
    let info = proc_pidinfo::<ProcBSDInfo>(Pid(pid)).ok()??;
    let name = info.pbi_comm.map(|c| c.to_ne_bytes()[0]);
    macos_parent(&name, info.pbi_ppid.0)
}

#[cfg(target_os = "macos")]
fn macos_parent(name: &[u8], parent: u32) -> Option<u32> {
    (!name.starts_with(b"codex\0")).then_some(parent)
}

#[cfg(target_os = "linux")]
fn shell_parent(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (head, fields) = stat.rsplit_once(") ")?;
    if head.ends_with("(codex") {
        return None;
    }
    fields.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn macos_walk_stops_at_codex() {
    assert_eq!(macos_parent(b"codex\0", 42), None);
    assert_eq!(macos_parent(b"codex-helper\0", 42), Some(42));
}
