use crate::domain::remote::{Deadline, DeviceId};
use std::time::Duration;
use tower_sessions::session::{Id, Record};

const MAX_ANONYMOUS: usize = 16;
const MAX_SIGNED_IN: usize = 16;
const MAX_PER_DEVICE: usize = 2;
/// The session value that names the signed-in device.
pub(super) const DEVICE: &str = "device";

#[derive(Debug)]
struct Row {
    record: Record,
    device: Option<DeviceId>,
    deadline: Deadline,
}

/// Finds the time left of a session.
pub(super) type Look = fn(&mut Sessions, Id, Duration) -> Option<Duration>;

/// All sessions, oldest first.
#[derive(Debug, Default)]
pub(super) struct Sessions(Vec<Row>);

fn device(record: &Record) -> Option<DeviceId> {
    let value = record.data.get(DEVICE)?;
    serde_json::from_value(value.clone()).ok()
}

impl Sessions {
    /// A third session of a device ends its oldest one.
    pub(super) fn create(&mut self, record: Record, now: Duration) -> bool {
        self.0.retain(|row| !row.deadline.is_over(now));
        let device = device(&record);
        if device.is_some() && self.count(device) >= MAX_PER_DEVICE {
            self.end_oldest(device);
        }
        let full = match device {
            Some(_) => self.0.len() - self.count(None) >= MAX_SIGNED_IN,
            None => self.count(None) >= MAX_ANONYMOUS,
        };
        if full {
            return false;
        }
        self.0.push(Row {
            record,
            device,
            deadline: Deadline::new(now),
        });
        true
    }

    fn count(&self, device: Option<DeviceId>) -> usize {
        self.0.iter().filter(|row| row.device == device).count()
    }

    fn end_oldest(&mut self, device: Option<DeviceId>) {
        if let Some(oldest) = self.0.iter().position(|row| row.device == device) {
            self.0.remove(oldest);
        }
    }

    fn live(&mut self, id: Id, now: Duration) -> Option<&mut Row> {
        let mut rows = self.0.iter_mut();
        rows.find(|row| row.record.id == id && !row.deadline.is_over(now))
    }

    /// Changes only a live session, and never its device.
    pub(super) fn save(&mut self, record: &Record, now: Duration) -> bool {
        let row = self.live(record.id, now);
        let Some(row) = row.filter(|row| row.device == device(record)) else {
            return false;
        };
        row.record = record.clone();
        true
    }

    /// Reading does not count as activity.
    pub(super) fn load(&mut self, id: Id, now: Duration) -> Option<&Record> {
        self.live(id, now).map(|row| &row.record)
    }

    /// Counts as activity. Returns the time left, or `None` when the session is over.
    pub(super) fn touch(&mut self, id: Id, now: Duration) -> Option<Duration> {
        self.live(id, now)?.deadline.touch(now);
        self.remaining(id, now)
    }

    /// Restarts the time of a signed-out browser only. Returns whether the session is live.
    pub(super) fn renew(&mut self, id: Id, now: Duration) -> bool {
        let Some(row) = self.live(id, now) else {
            return false;
        };
        if row.device.is_none() {
            row.deadline = Deadline::new(now);
        }
        true
    }

    /// Like `touch`, but does not count as activity.
    pub(super) fn remaining(&mut self, id: Id, now: Duration) -> Option<Duration> {
        self.live(id, now).map(|row| row.deadline.remaining(now))
    }

    pub(super) fn delete(&mut self, id: Id) {
        self.0.retain(|row| row.record.id != id);
    }

    /// Drops sessions that are over or whose device is not paired.
    pub(super) fn sweep(&mut self, paired: &[DeviceId], now: Duration) {
        let stays = |device: DeviceId| paired.contains(&device);
        self.0
            .retain(|row| !row.deadline.is_over(now) && row.device.is_none_or(stays));
    }

    #[cfg(test)]
    pub(super) fn age(&mut self, by: Duration) {
        let rows = self.0.iter_mut();
        rows.for_each(|row| row.deadline.age(by));
    }

    #[cfg(test)]
    pub(super) fn signed_in(&self) -> usize {
        self.0.iter().filter(|row| row.device.is_some()).count()
    }
}

#[cfg(test)]
mod tests;
