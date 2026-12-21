use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::World;
use crate::domain::slots::Clock;

const LONGEST_TEST: Duration = Duration::from_hours(24);

impl World {
    pub(crate) fn elapsed(&self) -> Duration {
        self.now.get()
    }

    /// Runs the action when the clock gets there.
    pub(crate) fn after(&self, seconds: u64, action: impl FnOnce(&Self) + 'static) {
        let time = self.now.get() + Duration::from_secs(seconds);
        self.scheduled.borrow_mut().push((time, Box::new(action)));
    }

    /// Moves to the next scheduled action within the limit, or to the limit.
    pub(super) fn step(&self, limit: Duration) {
        assert!(self.now.get() < LONGEST_TEST, "nothing ends this wait");
        let due = {
            let mut scheduled = self.scheduled.borrow_mut();
            scheduled.sort_by_key(|(time, _)| *time);
            let is_due = scheduled.first().is_some_and(|(time, _)| *time <= limit);
            is_due.then(|| scheduled.remove(0))
        };
        match due {
            Some((time, action)) => {
                self.now.set(time.max(self.now.get()));
                action(self);
            }
            None => self.now.set(limit),
        }
    }
}

impl Clock for World {
    fn now(&self) -> SystemTime {
        UNIX_EPOCH + self.now.get()
    }

    fn sleep(&self, time: Duration) {
        let limit = self.now.get() + time;
        while self.now.get() < limit {
            self.step(limit);
        }
    }

    fn jitter(&self, limit: u64) -> u64 {
        limit / 2
    }
}
