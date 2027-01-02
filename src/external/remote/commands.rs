//! What the owner does on the machine, with or without a running server.
mod caller;

use super::{
    background,
    devices::{DeviceFile, Error, Listed},
    folder::Folder,
    instance::{self, Off},
    kept,
    log::{Log, MAX_PAGES},
};
use crate::domain::remote::{DeviceId, DeviceName};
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
        if let Err(error) = log.locked_out(id) {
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

pub(crate) fn off(state: PathBuf) -> io::Result<(Off, bool)> {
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

    pub(super) fn finish(self) -> io::Result<(Off, bool)> {
        finish_off(&self.folder)
    }
}

pub(super) fn finish_off(folder: &Folder) -> io::Result<(Off, bool)> {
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
    let retained = Log::clear_pending(folder)?;
    recovered?;
    if disabled? && off == Off::Already {
        return Ok((Off::Stopped, retained));
    }
    Ok((off, retained))
}

pub(crate) fn take(state: PathBuf, id: &str) -> io::Result<Option<String>> {
    if !crate::domain::remote::message::valid_id(id) {
        return Ok(None);
    }
    let caller = caller::session();
    Log::new(Folder::open(state)?, MAX_PAGES)
        .take(id, caller.as_deref(), super::clock::seconds())
        .map_err(io::Error::other)
}
