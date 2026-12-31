use super::{DeviceFile, Error};
use crate::domain::remote::Event;
use crate::external::remote::{
    instance::Instance,
    log::{Log, MAX_PAGES},
};

impl DeviceFile {
    pub(in crate::external::remote) fn host(&self) -> Result<String, Error> {
        Ok(self.stored()?.host)
    }

    pub(in crate::external::remote) fn accept(
        &self,
        _offline: &Instance,
        host: &str,
        forget: Option<&str>,
    ) -> Result<(), Error> {
        let _lock = self.lock()?;
        let mut stored = self.stored()?;
        if stored.host == host {
            return Ok(());
        }
        if (!stored.host.is_empty() || !stored.devices.is_empty()) && forget != Some(&stored.host) {
            return Err(Error::Rejected);
        }
        let log = Log::new(self.folder.clone(), MAX_PAGES);
        for device in stored.devices.drain(..) {
            log.write(Event::LockedOut(device.id))?;
        }
        stored.host = host.into();
        self.save(&stored)
    }
}
