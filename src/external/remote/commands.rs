//! What the owner does on the machine, with or without a running server.
use super::{
    devices::{DeviceFile, Error, Listed},
    folder::Folder,
    instance::{self, Off},
    kept,
    log::{Log, MAX_PAGES},
};
use crate::domain::remote::{DeviceName, Event};
use std::{io, path::PathBuf, sync::Arc};

pub(crate) fn devices(state: PathBuf) -> Result<Vec<Listed>, Error> {
    let devices = DeviceFile::of_any_host(Folder::open(state)?).load()?;
    Ok(devices.iter().map(Listed::from).collect())
}

/// A log that cannot be written does not stop a lock-out.
pub(crate) fn lock_out(state: PathBuf, name: &DeviceName) -> Result<(), Error> {
    let folder = Folder::open(state)?;
    let device = DeviceFile::of_any_host(folder.clone()).remove(name)?;
    let _ = Log::new(folder, MAX_PAGES).write(Event::LockedOut(device));
    Ok(())
}

/// Reads neither the devices nor the log. Ends the sessions of a server that is off, too.
pub(crate) fn off(state: PathBuf) -> io::Result<Off> {
    let folder = Folder::open(state)?;
    let _lock = super::background::control(&folder)?;
    let disabled = super::background::disable(&folder);
    let off = instance::end(&folder)?;
    kept::forget(&folder)?;
    if off == Off::Killed {
        Arc::new(Log::new(folder.clone(), MAX_PAGES)).write_stopped();
    }
    if let Some(_instance) = instance::Instance::take(&folder)? {
        super::route::recover(&folder, &super::tailscale::control::Serve)?;
    }
    if disabled? && off == Off::Already {
        return Ok(Off::Stopped);
    }
    Ok(off)
}
