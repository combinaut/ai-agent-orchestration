use super::Device;
use crate::{
    domain::remote::{DeviceId, DeviceName},
    external::remote::clock,
};
use time::Date;

/// What the owner sees of a device.
pub(crate) struct Listed {
    pub(crate) name: DeviceName,
    pub(crate) id: DeviceId,
    pub(crate) paired: Date,
}

impl From<&Device> for Listed {
    fn from(device: &Device) -> Self {
        Self {
            name: device.name.clone(),
            id: device.id,
            paired: clock::utc(device.paired).date(),
        }
    }
}
