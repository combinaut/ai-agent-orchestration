use std::time::Duration;

/// The time for each step of pairing and signing in.
pub(crate) const STEP: Duration = Duration::from_mins(5);

/// A session ends after `limit` without use. All times are measured since the machine started.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Deadline {
    active: Duration,
    /// Time without use before `active`.
    idle: Duration,
    limit: Duration,
}

impl Deadline {
    pub(crate) fn new(now: Duration, limit: Duration) -> Self {
        Self::resumed(now, Duration::ZERO, limit)
    }

    /// A session that is `idle` for some time already.
    pub(crate) fn resumed(now: Duration, idle: Duration, limit: Duration) -> Self {
        Self {
            active: now,
            idle,
            limit,
        }
    }

    /// Use that is older than the latest known use changes nothing.
    pub(crate) fn touch(&mut self, used: Duration, limit: Duration) {
        if used >= self.active {
            *self = Self::new(used, limit);
        }
    }

    /// Never gives time.
    pub(crate) fn shorten(&mut self, limit: Duration) {
        self.limit = self.limit.min(limit);
    }

    pub(crate) fn limit(&self) -> Duration {
        self.limit
    }

    #[cfg(test)]
    pub(crate) fn age(&mut self, by: Duration) {
        self.active = self.active.checked_sub(by).unwrap();
    }

    pub(crate) fn idle(&self, now: Duration) -> Duration {
        self.idle.saturating_add(now.saturating_sub(self.active))
    }

    pub(crate) fn remaining(&self, now: Duration) -> Duration {
        self.limit.saturating_sub(self.idle(now))
    }

    pub(crate) fn is_over(&self, now: Duration) -> bool {
        self.remaining(now).is_zero()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Duration = Duration::from_secs(1000);
    const DAY: u64 = 86400;

    fn after(seconds: u64) -> Duration {
        START + Duration::from_secs(seconds)
    }

    fn days(count: u64) -> Duration {
        Duration::from_secs(count * DAY)
    }

    #[test]
    fn a_session_ends_after_its_limit_without_use() {
        for limit in [300, 30 * DAY] {
            let time = Duration::from_secs(limit);
            let mut deadline = Deadline::new(START, time);
            assert!(!deadline.is_over(after(limit - 1)));
            assert!(deadline.is_over(after(limit)));
            deadline.touch(after(limit - 1), time);
            assert!(!deadline.is_over(after(2 * limit - 2)));
            assert!(deadline.is_over(after(2 * limit - 1)));
        }
    }

    #[test]
    fn use_every_few_minutes_keeps_a_session_for_hours() {
        let mut deadline = Deadline::new(START, STEP);
        for minute in (4..240).step_by(4) {
            assert!(!deadline.is_over(after(minute * 60)), "{minute}");
            deadline.touch(after(minute * 60), STEP);
        }
    }

    #[test]
    fn a_late_report_of_older_use_changes_nothing() {
        let mut deadline = Deadline::new(START, STEP);
        deadline.touch(after(100), STEP);
        deadline.touch(after(40), days(30));
        assert_eq!(deadline.remaining(after(100)), STEP);
    }

    #[test]
    fn a_shorter_limit_counts_at_once_and_a_longer_one_from_the_next_use() {
        let mut deadline = Deadline::new(START, days(30));
        deadline.shorten(days(7));
        assert_eq!(deadline.remaining(after(DAY)), days(6));
        deadline.shorten(days(30));
        assert_eq!(deadline.remaining(after(DAY)), days(6));
        deadline.touch(after(DAY), days(30));
        assert_eq!(deadline.remaining(after(DAY)), days(30));
    }

    #[test]
    fn time_before_a_restart_counts_until_the_next_use() {
        let mut deadline = Deadline::resumed(START, days(5), days(30));
        assert_eq!(deadline.remaining(after(DAY)), days(24));
        deadline.shorten(days(6));
        assert!(deadline.is_over(after(DAY)));
        deadline.touch(after(DAY), days(6));
        assert_eq!(deadline.remaining(after(DAY)), days(6));
    }
}
