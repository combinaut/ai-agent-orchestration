use super::{clock, devices::Listed, log::Glance};
use crate::domain::remote::{DeviceId, Stay, agents::clean_text};
use serde::Serialize;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(super) struct Safety {
    captured_utc: u64,
    /// How long a phone stays signed in without use.
    stay: &'static str,
    devices: Vec<PairedDevice>,
    log: Option<ActivityLog>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
struct PairedDevice {
    name: String,
    paired: String,
    current: bool,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
struct ActivityLog {
    percent: u32,
    full: bool,
    entries: Vec<Activity>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
struct Activity {
    event: String,
    device: Option<String>,
    time_utc: i64,
}

impl Safety {
    pub(super) fn new(
        devices: &[Listed],
        own: DeviceId,
        stay: Stay,
        glance: Option<&Glance>,
    ) -> Self {
        Self {
            captured_utc: clock::since_1970(),
            stay: stay.name,
            devices: devices
                .iter()
                .map(|d| PairedDevice {
                    name: device_label(d),
                    paired: d.paired.to_string(),
                    current: d.id == own,
                })
                .collect(),
            log: glance.map(|g| ActivityLog {
                percent: g.percent,
                full: g.full,
                entries: g
                    .entries
                    .iter()
                    .map(|e| Activity {
                        event: clean_text(&e.event, 64),
                        device: e.device.as_deref().map(|id| named(id, devices)),
                        time_utc: e.time.unix_timestamp(),
                    })
                    .collect(),
            }),
        }
    }
}

fn device_label(device: &Listed) -> String {
    crate::domain::remote::agents::safe_name(device.name.as_str(), "Device", 64)
}

fn named(id: &str, devices: &[Listed]) -> String {
    let device = devices.iter().find(|one| one.id.uuid().to_string() == id);
    device.map_or_else(|| "A removed device".into(), device_label)
}

#[cfg(test)]
mod tests;
