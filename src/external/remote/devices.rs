use super::folder::{Folder, Identity};
use crate::domain::remote::{DeviceId, DeviceName, MAX_DEVICES, counter_advances};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, TryLockError},
    io,
    path::PathBuf,
    time::{Duration, Instant},
};
use webauthn_rs::prelude::{AuthenticationResult, Passkey};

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
    #[error("the device is no longer paired or its counter went back")]
    Rejected,
    #[error("the device file would be too large")]
    TooLarge,
    #[error(transparent)]
    Log(#[from] super::log::Error),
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
    /// The last counter that the passkey sent.
    pub(super) counter: u32,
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

    /// Saves when the edit reports a change.
    fn change(
        &self,
        edit: impl FnOnce(&mut Vec<Device>) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        let _lock = self.lock()?;
        let mut devices = self.load()?;
        if edit(&mut devices)? {
            self.save(devices)?;
        }
        Ok(())
    }

    /// Refuses when one of the `seen` devices is gone.
    pub(super) fn add(&self, device: Device, seen: &[DeviceId]) -> Result<(), Error> {
        self.change(|devices| {
            let paired = |id: &DeviceId| devices.iter().any(|device| device.id == *id);
            if !seen.iter().all(paired) {
                return Err(Error::Rejected);
            }
            if devices.len() >= MAX_DEVICES {
                return Err(Error::Full);
            }
            if devices.iter().any(|other| conflicts(&device, other)) {
                return Err(Error::Duplicate);
            }
            devices.push(device);
            Ok(true)
        })
    }

    /// Returns the device that signed in.
    pub(super) fn record(&self, result: &AuthenticationResult) -> Result<DeviceId, Error> {
        let mut signed_in = Err(Error::Rejected);
        self.change(|devices| {
            let mut all = devices.iter_mut();
            let device = all
                .find(|device| device.key.cred_id() == result.cred_id())
                .filter(|device| counter_advances(device.counter, result.counter()))
                .ok_or(Error::Rejected)?;
            signed_in = Ok(device.id);
            let changed = device.key.update_credential(result);
            let advanced = device.counter != result.counter();
            device.counter = result.counter();
            Ok(advanced || changed == Some(true))
        })?;
        signed_in
    }

    fn save(&self, devices: Vec<Device>) -> Result<(), Error> {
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
        Ok(())
    }

    /// Changes with every save.
    pub(super) fn identity(&self) -> io::Result<Option<Identity>> {
        self.folder.identity(FILE)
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
