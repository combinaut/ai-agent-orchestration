//! The value that tells a phone that no sign-out came in between.
use super::Sessions;
use crate::{domain::remote::DeviceId, external::remote::secret};
use std::io;

impl Sessions {
    /// Random per paired device. A lock keeps it, a sign-out changes it.
    pub(in crate::external::remote) fn mark(&mut self, device: DeviceId) -> io::Result<String> {
        if let Some(mark) = self.marks.get(&device) {
            return Ok(mark.clone());
        }
        let mark = secret()?;
        self.marks.insert(device, mark.clone());
        self.changed = true;
        Ok(mark)
    }

    pub(in crate::external::remote) fn drop_mark(&mut self, device: DeviceId) {
        self.changed |= self.marks.remove(&device).is_some();
    }
}
