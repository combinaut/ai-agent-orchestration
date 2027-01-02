mod keeping;
mod marks;

use super::kept::Key;
use crate::domain::remote::{Deadline, DeviceId, STEP, Stay};
use serde_json::Value;
use std::{collections::HashMap, time::Duration};
use tower_sessions::session::{Id, Record};

const MAX_ANONYMOUS: usize = 16;
pub(super) const MAX_SIGNED_IN: usize = 16;
const MAX_PER_DEVICE: usize = 2;
/// The session value that names the signed-in device.
pub(super) const DEVICE: &str = "device";

#[derive(Debug)]
struct Row {
    key: Key,
    data: HashMap<String, Value>,
    device: Option<DeviceId>,
    deadline: Deadline,
    /// When the cookie and the file last got a new end, and for which limit.
    renewed: (Duration, Duration),
}

impl Row {
    fn new(
        key: Key,
        data: HashMap<String, Value>,
        device: Option<DeviceId>,
        deadline: Deadline,
        now: Duration,
    ) -> Self {
        Self {
            key,
            data,
            device,
            deadline,
            renewed: (now, deadline.limit()),
        }
    }
}

/// All sessions, oldest first.
#[derive(Debug, Default)]
pub(super) struct Sessions {
    rows: Vec<Row>,
    stay: Stay,
    /// Of paired devices only.
    marks: HashMap<DeviceId, String>,
    /// The file does not have the signed-in sessions as they are.
    changed: bool,
}

fn device(record: &Record) -> Option<DeviceId> {
    let value = record.data.get(DEVICE)?;
    serde_json::from_value(value.clone()).ok()
}

impl Sessions {
    pub(super) fn activity(&self, now: Duration) -> Vec<(DeviceId, u64)> {
        self.rows
            .iter()
            .filter(|row| !row.deadline.is_over(now))
            .filter_map(|row| Some((row.device?, row.deadline.idle(now).as_secs())))
            .collect()
    }
    /// A third session of a device ends its oldest one.
    pub(super) fn create(&mut self, record: &Record, now: Duration) -> bool {
        self.retain(|row| !row.deadline.is_over(now));
        let device = device(record);
        if device.is_some() && self.count(device) >= MAX_PER_DEVICE {
            self.end_oldest(device);
        }
        let full = match device {
            Some(_) => self.rows.len() - self.count(None) >= MAX_SIGNED_IN,
            None => self.count(None) >= MAX_ANONYMOUS,
        };
        if full {
            return false;
        }
        let limit = device.map_or(STEP, |_| self.stay.limit);
        let deadline = Deadline::new(now, limit);
        let row = Row::new(
            Key::of(record.id),
            record.data.clone(),
            device,
            deadline,
            now,
        );
        self.changed |= device.is_some();
        self.rows.push(row);
        true
    }

    fn retain(&mut self, stays: impl Fn(&Row) -> bool) {
        let changed = &mut self.changed;
        self.rows.retain(|row| {
            let stays = stays(row);
            *changed |= !stays && row.device.is_some();
            stays
        });
    }

    fn count(&self, device: Option<DeviceId>) -> usize {
        self.rows.iter().filter(|row| row.device == device).count()
    }

    fn end_oldest(&mut self, device: Option<DeviceId>) {
        if let Some(oldest) = self.rows.iter().position(|row| row.device == device) {
            self.rows.remove(oldest);
        }
    }

    /// Compares with every row, whichever matches.
    fn live(&mut self, id: Id, now: Duration) -> Option<&mut Row> {
        let key = Key::of(id);
        let mut found = None;
        for row in &mut self.rows {
            if row.key.same(&key) {
                found = Some(row);
            }
        }
        found.filter(|row| !row.deadline.is_over(now))
    }

    /// Changes only a live session, and never its device.
    pub(super) fn save(&mut self, record: &Record, now: Duration) -> bool {
        let row = self.live(record.id, now);
        let Some(row) = row.filter(|row| row.device == device(record)) else {
            return false;
        };
        row.data.clone_from(&record.data);
        true
    }

    /// Reading does not count as activity.
    pub(super) fn load(&mut self, id: Id, now: Duration) -> Option<HashMap<String, Value>> {
        self.live(id, now).map(|row| row.data.clone())
    }

    /// Counts as activity `ago` before now. Returns the time left, or `None` when the session is over.
    pub(super) fn touch(&mut self, id: Id, now: Duration, ago: Duration) -> Option<Duration> {
        let limit = self.stay.limit;
        let row = self.live(id, now)?;
        row.deadline.touch(now.saturating_sub(ago), limit);
        self.remaining(id, now)
    }

    /// Restarts the time of a signed-out browser only. Returns whether the session is live.
    pub(super) fn renew(&mut self, id: Id, now: Duration) -> bool {
        let Some(row) = self.live(id, now) else {
            return false;
        };
        if row.device.is_none() {
            row.deadline = Deadline::new(now, STEP);
        }
        true
    }

    /// Like `touch`, but does not count as activity.
    pub(super) fn remaining(&mut self, id: Id, now: Duration) -> Option<Duration> {
        self.live(id, now).map(|row| row.deadline.remaining(now))
    }

    pub(super) fn delete(&mut self, id: Id) {
        let key = Key::of(id);
        self.retain(|row| !row.key.same(&key));
    }

    /// Drops sessions that are over or whose device is not paired.
    pub(super) fn sweep(&mut self, paired: &[DeviceId], now: Duration) {
        let stays = |device: DeviceId| paired.contains(&device);
        self.retain(|row| !row.deadline.is_over(now) && row.device.is_none_or(stays));
        self.marks.retain(|device, _| stays(*device));
    }

    #[cfg(test)]
    pub(super) fn age(&mut self, by: Duration) {
        let rows = self.rows.iter_mut();
        rows.for_each(|row| {
            row.deadline.age(by);
            row.renewed.0 = row.renewed.0.saturating_sub(by);
        });
    }

    #[cfg(test)]
    pub(super) fn signed_in(&self) -> usize {
        self.rows.iter().filter(|row| row.device.is_some()).count()
    }
}

#[cfg(test)]
mod tests;
