//! What the owner does on the machine, with or without a running server.
use super::{
    background,
    devices::{DeviceFile, Error, Listed},
    folder::Folder,
    instance::{self, Off},
    kept,
    log::{Log, MAX_PAGES},
};
use crate::domain::remote::{DeviceName, Event};
use std::{fs::File, io, path::PathBuf, sync::Arc};

pub(crate) fn expire_uploads(state: &std::path::Path) {
    if !state.join("log.db").exists() {
        return;
    }
    let Ok(folder) = Folder::open(state.to_owned()) else {
        return;
    };
    if instance::running(&folder).unwrap_or(true) {
        return;
    }
    if let Err(error) = Log::new(folder, MAX_PAGES).sweep(super::clock::seconds(), false) {
        eprintln!("orch: could not clear expired phone files: {error}");
    }
}

pub(crate) fn devices(state: PathBuf) -> Result<Vec<Listed>, Error> {
    let devices = DeviceFile::of_any_host(Folder::open(state)?).load()?;
    Ok(devices.iter().map(Listed::from).collect())
}

/// A log that cannot be written does not stop a lock-out.
pub(crate) fn lock_out(state: PathBuf, name: &DeviceName) -> Result<(), Error> {
    LockOut::begin(Folder::open(state)?, name)?.finish()
}

const PENDING: &str = "lock-out.json";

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
        let id = DeviceFile::of_any_host(change.folder.clone()).find(name)?;
        change
            .folder
            .replace(PENDING, &serde_json::to_vec(&id).map_err(io::Error::from)?)?;
        Ok(change)
    }

    pub(super) fn finish(&self) -> Result<(), Error> {
        let Some(bytes) = self.folder.read(PENDING, 64)? else {
            return Ok(());
        };
        let id = serde_json::from_slice(&bytes).map_err(io::Error::from)?;
        DeviceFile::of_any_host(self.folder.clone()).remove(id)?;
        crate::external::publish::remove_if_exists(&self.folder.path(PENDING))?;
        let _ = Log::new(self.folder.clone(), MAX_PAGES).write(Event::LockedOut(id));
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
    let Some(_instance) = instance::Instance::take(folder)? else {
        return Err(io::Error::other("Remote restarted during shutdown."));
    };
    let recovered = super::route::recover(folder, &super::tailscale::control::Serve);
    if folder.identity("log.db")?.is_some() || folder.path("uploads").exists() {
        match Log::new(folder.clone(), MAX_PAGES).cancel_all() {
            Ok(true) => println!("Files taken by agents stay for up to 24 hours after pickup."),
            Ok(false) => (),
            Err(error) => {
                eprintln!("orch: could not clear pending phone messages and files: {error}");
            }
        }
    }
    recovered?;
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
    (!name.starts_with(b"codex\0")).then_some(info.pbi_ppid.0)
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
