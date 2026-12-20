//! Places for heavy jobs, shared by every session on the machine.

use crate::external::files::{FolderLock, LockAttempt, Occupant, SavedStart, SlotFolder};
mod admission;
mod error;
mod event;
mod name;
mod ports;
mod record;
mod settings;
mod stop;
mod take;
#[cfg(test)]
mod testing;

pub(crate) use admission::{LOCK_MAX_AGE, lock_is_abandoned};
pub(crate) use error::SlotError;
pub(crate) use name::{Note, SlotName};
pub(crate) use ports::{Clock, Happening, Identity, Interrupt, JobRunner, Processes, Signal};
pub(crate) use record::{Entry, PidField, ProcessId, Record, SlotFile};
pub(crate) use settings::{Settings, Values, whole_number};
pub(crate) use take::Request;

use std::time::{Duration, SystemTime};

/// Time between two looks at a lock or a process.
const POLL: Duration = Duration::from_millis(50);

pub(crate) struct Slots<'a, P, C> {
    pub(crate) files: &'a SlotFolder,
    pub(crate) processes: &'a P,
    pub(crate) clock: &'a C,
    pub(crate) settings: &'a Settings,
}

impl<P: Processes, C: Clock> Slots<'_, P, C> {
    /// Removes dead records and returns the number of slots in use.
    pub(crate) fn count(&self) -> Result<usize, SlotError> {
        if !self.files.exists() {
            return Ok(0);
        }
        let deadline = self.clock.now() + LOCK_MAX_AGE;
        let _lock = self
            .lock(deadline, |time| {
                self.clock.sleep(time);
                Ok(())
            })?
            .ok_or_else(|| SlotError::LockHeld(self.settings.dir.clone()))?;
        self.sweep()
    }

    /// One line per slot: name, pid, age, note and state.
    pub(crate) fn list(&self) -> Result<Vec<String>, SlotError> {
        let now = self.clock.now();
        let line = |entry: &SlotFile| self.describe(entry, now);
        Ok(self.files.entries()?.iter().map(line).collect())
    }

    fn describe(&self, file: &SlotFile, now: SystemTime) -> String {
        let text = match &file.entry {
            Entry::Readable { record, .. } => record.text.as_str(),
            Entry::Unreadable => "unreadable",
        };
        format!(
            "{} pid={} age={}s note={} {}",
            file.name.display(),
            if text.is_empty() { "invalid" } else { text },
            now.duration_since(file.modified)
                .unwrap_or_default()
                .as_secs(),
            self.files.read_note(&file.name).as_deref().unwrap_or("-"),
            if file.entry.is_live(self.processes) {
                "live"
            } else {
                "stale"
            }
        )
    }

    /// Call it with the lock held.
    fn sweep(&self) -> Result<usize, SlotError> {
        let mut used = 0;
        for file in self.files.entries()? {
            if file.entry.is_live(self.processes) {
                used += 1;
            } else if let Entry::Readable {
                record,
                is_link: false,
            } = file.entry
                && record.has_valid_ids()
            {
                self.files.remove(&file.name)?;
            }
        }
        Ok(used)
    }

    /// Returns `None` when the lock is still held at the deadline.
    fn lock(
        &self,
        deadline: SystemTime,
        mut pause: impl FnMut(Duration) -> Result<(), SlotError>,
    ) -> Result<Option<FolderLock>, SlotError> {
        loop {
            let now = self.clock.now();
            let blocked = match self.files.try_lock(now, self.processes)? {
                LockAttempt::Acquired(lock) => return Ok(Some(lock)),
                LockAttempt::Busy => Ok(None),
                LockAttempt::NotAFolder(path) => Err(SlotError::NotAFolder(path)),
            };
            if now >= deadline {
                return blocked;
            }
            let retry = POLL + Duration::from_millis(self.clock.jitter(51));
            pause(retry.min(deadline.duration_since(now).unwrap_or_default()))?;
        }
    }

    /// Returns whether the condition came true within the limit.
    fn wait_until(&self, limit: Duration, condition: impl Fn() -> bool) -> bool {
        let deadline = self.clock.now() + limit;
        while !condition() {
            if self.clock.now() >= deadline {
                return false;
            }
            self.clock.sleep(POLL);
        }
        true
    }
}

#[cfg(test)]
mod tests;
