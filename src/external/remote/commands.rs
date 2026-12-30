//! What the owner does on the machine, with or without a running server.
use super::{
    devices::{DeviceFile, Error},
    folder::Folder,
    instance::{self, Off},
    log::{Log, MAX_PAGES},
};
use crate::domain::remote::{DeviceId, DeviceName, Event};
use std::{io, path::PathBuf, sync::Arc};

pub(crate) struct Listed {
    pub(crate) name: DeviceName,
    pub(crate) id: DeviceId,
    /// Seconds since 1970.
    pub(crate) paired: u64,
}

pub(crate) fn devices(state: PathBuf) -> Result<Vec<Listed>, Error> {
    let devices = DeviceFile::of_any_host(Folder::open(state)?).load()?;
    let listed = devices.into_iter().map(|device| Listed {
        name: device.name,
        id: device.id,
        paired: device.paired,
    });
    Ok(listed.collect())
}

/// A log that cannot be written does not stop a lock-out.
pub(crate) fn lock_out(state: PathBuf, name: &DeviceName) -> Result<(), Error> {
    let folder = Folder::open(state)?;
    let device = DeviceFile::of_any_host(folder.clone()).remove(name)?;
    let _ = Log::new(folder, MAX_PAGES).write(Event::LockedOut(device));
    Ok(())
}

/// Reads neither the devices nor the log.
pub(crate) fn off(state: PathBuf) -> io::Result<Off> {
    let folder = Folder::open(state)?;
    let off = instance::end(&folder)?;
    if off == Off::Killed {
        Arc::new(Log::new(folder, MAX_PAGES)).write_stopped();
    }
    Ok(off)
}
