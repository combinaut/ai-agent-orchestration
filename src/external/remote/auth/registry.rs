use crate::external::remote::{
    devices::{Device, DeviceFile, Error},
    folder::Identity,
};
use webauthn_rs::prelude::Passkey;

/// The paired devices as last read, with the identity of the file they came from.
#[derive(Default)]
pub(super) struct Registry {
    pub(super) devices: Vec<Device>,
    source: Option<Identity>,
}

impl Registry {
    /// Returns whether a device is gone.
    pub(super) fn refresh(&mut self, file: &DeviceFile) -> Result<bool, Error> {
        let source = file.identity()?;
        if source == self.source {
            return Ok(false);
        }
        let devices = file.load()?;
        let kept = |old: &Device| devices.iter().any(|device| device.id == old.id);
        let gone = !self.devices.iter().all(kept);
        self.devices = devices;
        self.source = source;
        Ok(gone)
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &Passkey> {
        self.devices.iter().map(|device| &device.key)
    }
}
