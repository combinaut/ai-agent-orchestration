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
    if let Some(_instance) = instance::Instance::take(folder)? {
        super::route::recover(folder, &super::tailscale::control::Serve)?;
    }
    if folder.identity("log.db")?.is_some()
        && let Err(error) = Log::new(folder.clone(), MAX_PAGES).cancel_all()
    {
        eprintln!("orch: could not cancel pending phone messages: {error}");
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
    let caller = std::env::var("CLAUDE_CODE_SESSION_ID")
        .or_else(|_| std::env::var("CODEX_THREAD_ID"))
        .ok();
    Log::new(Folder::open(state)?, MAX_PAGES)
        .take(id, caller.as_deref(), super::clock::seconds())
        .map_err(io::Error::other)
}
