//! Places for heavy jobs, shared by every session on the machine.

use crate::external::files::{FolderLock, SlotFolder};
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
pub(crate) use ports::{
    Clock, Happening, Identity, Interrupt, JobRunner, LockAttempt, Occupant, Processes, SavedStart,
    Signal,
};
pub(crate) use record::{Entry, PidField, ProcessId, Record, SlotFile};
pub(crate) use settings::{Settings, Values, whole_number};
pub(crate) use stop::{Refusal, StopStep};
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
mod tests {
    use super::testing::World;
    use super::*;

    #[test]
    fn list_shows_note_age_and_state() {
        let world = World::new();
        world.add_process(12);
        world.add_slot("a-live", "12");
        world.set_note("a-live", "unit tests");
        world.add_slot("a-stale", "13");
        world.add_slot("a-empty", "");
        world.sleep(Duration::from_secs(7));
        assert_eq!(
            world.slots().list().unwrap(),
            [
                "a-empty pid=invalid age=7s note=- stale",
                "a-live pid=12 age=7s note=unit tests live",
                "a-stale pid=13 age=7s note=- stale",
            ]
        );
        assert_eq!(world.slot_names().len(), 3);
    }

    #[test]
    fn count_keeps_live_and_unclear_records_and_removes_dead_ones() {
        let world = World::new();
        world.add_process(12);
        world.add_group_member(40, 41);
        for (name, content) in [
            ("a-pid", "12 999"),
            ("a-group", "999 40"),
            ("a-group-of-pid", "40"),
            ("a-malformed-live", "12 unknown"),
            ("a-malformed", "999 unknown"),
            ("a-three-words", "999 998 x"),
            ("a-dead", "999 998"),
            ("a-dead-pid", "999"),
        ] {
            world.add_slot(name, content);
        }
        world.add_link("a-live-link", "12");
        world.add_link("a-dead-link", "999");
        world.set_note("a-dead", "old");
        assert_eq!(world.slots().count(), Ok(5));
        assert_eq!(
            world.slot_names(),
            [
                "a-dead-link",
                "a-group",
                "a-group-of-pid",
                "a-live-link",
                "a-malformed",
                "a-malformed-live",
                "a-pid",
                "a-three-words",
            ]
        );
        assert_eq!(world.note("a-dead"), None);
        assert!(!world.is_locked());
    }

    #[test]
    fn lock_retry_uses_jitter_and_stops_at_the_deadline() {
        let world = World::new();
        world.hold_lock();
        let mut pauses = Vec::new();
        let deadline = world.now() + Duration::from_millis(90);
        let lock = world
            .slots()
            .lock(deadline, |time| {
                pauses.push(time.as_millis());
                world.sleep(time);
                Ok(())
            })
            .unwrap();
        assert!(lock.is_none());
        assert_eq!(pauses, [75, 15]);
    }

    #[test]
    fn count_gives_up_on_a_held_lock() {
        let world = World::new();
        world.add_slot("a-dead", "999");
        world.hold_lock();
        let error = world.slots().count().unwrap_err();
        assert_eq!(error.exit_code(), 75);
        assert_eq!(world.elapsed(), LOCK_MAX_AGE);
        assert_eq!(world.slot_names(), ["a-dead"]);
    }
}
