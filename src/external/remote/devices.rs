use super::folder::Folder;
use crate::domain::remote::{DeviceId, DeviceName, MAX_DEVICES};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, TryLockError},
    io,
    path::PathBuf,
    time::{Duration, Instant},
};
use webauthn_rs::prelude::Passkey;

const FILE: &str = "devices.json";
const LOCK: &str = "devices.lock";
const LOCK_WAIT: Duration = Duration::from_secs(1);
const MAX_BYTES: u64 = 65536;
const VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("cannot read {0}: {1}. Nobody can sign in. Move the file away and pair again")]
    Damaged(PathBuf, String),
    #[error("another change of the device file is running")]
    Busy,
    #[error("{MAX_DEVICES} devices are paired already")]
    Full,
    #[error("a device with this name or passkey is paired already")]
    Duplicate,
    #[error("the device file would be too large")]
    TooLarge,
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Device {
    pub(super) id: DeviceId,
    pub(super) name: DeviceName,
    /// Seconds since 1970.
    pub(super) paired: u64,
    pub(super) key: Passkey,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    host: String,
    devices: Vec<Device>,
}

/// The paired devices of one host name.
pub(super) struct DeviceFile {
    folder: Folder,
    host: String,
}

fn conflicts(one: &Device, other: &Device) -> bool {
    one.id == other.id || one.name.same(&other.name) || one.key == other.key
}

fn check(stored: &Stored, host: &str) -> Result<(), String> {
    if stored.version != VERSION {
        return Err("unknown version".into());
    }
    if stored.host != host {
        return Err(format!("it belongs to {}", stored.host));
    }
    if stored.devices.len() > MAX_DEVICES {
        return Err("too many devices".into());
    }
    let mut rest = stored.devices.as_slice();
    while let Some((device, others)) = rest.split_first() {
        if others.iter().any(|other| conflicts(device, other)) {
            return Err("a device is listed twice".into());
        }
        rest = others;
    }
    Ok(())
}

impl DeviceFile {
    pub(super) fn new(folder: Folder, host: String) -> Self {
        Self { folder, host }
    }

    /// A missing file means that no device is paired.
    pub(super) fn load(&self) -> Result<Vec<Device>, Error> {
        let damaged = |reason: String| Error::Damaged(self.folder.path(FILE), reason);
        let read = self.folder.read(FILE, MAX_BYTES);
        let Some(bytes) = read.map_err(|e| damaged(e.to_string()))? else {
            return Ok(Vec::new());
        };
        let stored: Stored =
            serde_json::from_slice(&bytes).map_err(|_| damaged("unknown content".into()))?;
        check(&stored, &self.host).map_err(damaged)?;
        Ok(stored.devices)
    }

    /// Returns the devices as saved.
    pub(super) fn add(&self, device: Device) -> Result<Vec<Device>, Error> {
        let _lock = self.lock()?;
        let mut devices = self.load()?;
        if devices.len() >= MAX_DEVICES {
            return Err(Error::Full);
        }
        if devices.iter().any(|other| conflicts(&device, other)) {
            return Err(Error::Duplicate);
        }
        devices.push(device);
        self.save(devices)
    }

    fn save(&self, devices: Vec<Device>) -> Result<Vec<Device>, Error> {
        let stored = Stored {
            version: VERSION,
            host: self.host.clone(),
            devices,
        };
        let bytes = serde_json::to_vec(&stored).map_err(io::Error::from)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        self.folder.replace(FILE, &bytes)?;
        Ok(stored.devices)
    }

    fn lock(&self) -> Result<File, Error> {
        let file = self.folder.open_or_create(LOCK)?;
        let until = Instant::now() + LOCK_WAIT;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::Error(e)) => return Err(e.into()),
                Err(TryLockError::WouldBlock) if Instant::now() >= until => {
                    return Err(Error::Busy);
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
