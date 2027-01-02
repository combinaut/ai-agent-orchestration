//! The file that carries signed-in sessions over a restart.
mod key;

use super::{clock, folder::Folder, sessions::MAX_SIGNED_IN};
use crate::{domain::remote::DeviceId, external::publish::remove_if_exists};
pub(super) use key::Key;
use serde::{Deserialize, Deserializer, Serialize};
use std::{io, time::Duration};

const FILE: &str = "sessions.json";
const MAX_BYTES: u64 = 8192;
const VERSION: u32 = 1;

/// Seconds of both clocks at one moment.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stamp {
    /// Since 1970.
    pub(super) calendar: u64,
    /// Since the machine started.
    pub(super) machine: u64,
}

impl Stamp {
    pub(super) fn now() -> Self {
        Self {
            calendar: clock::since_1970(),
            machine: clock::now().as_secs(),
        }
    }

    /// The longer time that the two clocks tell. `None` when the calendar went back.
    pub(super) fn elapsed(self, now: Self) -> Option<Duration> {
        let calendar = now.calendar.checked_sub(self.calendar)?;
        let machine = now.machine.checked_sub(self.machine);
        let machine = machine.unwrap_or(now.machine);
        Some(Duration::from_secs(calendar.max(machine)))
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct KeptSession {
    pub(super) key: Key,
    pub(super) device: DeviceId,
    /// 32 hex digits. Anything else counts as none.
    #[serde(
        default,
        deserialize_with = "whole_mark",
        skip_serializing_if = "Option::is_none"
    )]
    pub(super) mark: Option<String>,
    /// Seconds without use when the file was written.
    pub(super) idle: u64,
    /// Seconds that the session lasts without use.
    pub(super) limit: u64,
}

fn whole_mark<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    let found = serde_json::Value::deserialize(from)?;
    let is_digit = |byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    let is_whole = |mark: &&str| mark.len() == 32 && mark.bytes().all(is_digit);
    Ok(found.as_str().filter(is_whole).map(str::to_owned))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Kept {
    version: u32,
    pub(super) written: Stamp,
    pub(super) sessions: Vec<KeptSession>,
}

impl Kept {
    pub(super) fn new(written: Stamp, sessions: Vec<KeptSession>) -> Self {
        Self {
            version: VERSION,
            written,
            sessions,
        }
    }

    /// Returns `None` for a missing file. An error names no content.
    pub(super) fn read(folder: &Folder) -> io::Result<Option<Self>> {
        let Some(bytes) = folder.read(FILE, MAX_BYTES)? else {
            return Ok(None);
        };
        let unknown = || io::Error::other("unknown content");
        let kept: Self = serde_json::from_slice(&bytes).map_err(|_| unknown())?;
        let valid = kept.version == VERSION && kept.sessions.len() <= MAX_SIGNED_IN;
        valid.then_some(Some(kept)).ok_or_else(unknown)
    }

    pub(super) fn write(&self, folder: &Folder) -> io::Result<()> {
        folder.replace(FILE, &serde_json::to_vec(self)?)
    }
}

/// Signs every phone out for the next start.
pub(super) fn forget(folder: &Folder) -> io::Result<()> {
    remove_if_exists(&folder.path(FILE))
}

#[cfg(test)]
mod tests;
