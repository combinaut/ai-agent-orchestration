use std::time::Duration;

const IDLE: Duration = Duration::from_mins(5);

/// A session ends after five minutes without use. All times are measured since the machine started.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Deadline {
    active: Duration,
}

impl Deadline {
    pub(crate) fn new(now: Duration) -> Self {
        Self { active: now }
    }

    /// Use that is older than the latest known use changes nothing.
    pub(crate) fn touch(&mut self, used: Duration) {
        self.active = self.active.max(used);
    }

    #[cfg(test)]
    pub(crate) fn age(&mut self, by: Duration) {
        self.active = self.active.checked_sub(by).unwrap();
    }

    pub(crate) fn remaining(&self, now: Duration) -> Duration {
        IDLE.saturating_sub(now.saturating_sub(self.active))
    }

    pub(crate) fn is_over(&self, now: Duration) -> bool {
        self.remaining(now).is_zero()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Duration = Duration::from_secs(1000);

    fn after(seconds: u64) -> Duration {
        START + Duration::from_secs(seconds)
    }

    #[test]
    fn five_idle_minutes_end_a_session() {
        let mut deadline = Deadline::new(START);
        assert!(!deadline.is_over(after(299)));
        assert!(deadline.is_over(after(300)));
        deadline.touch(after(299));
        assert!(!deadline.is_over(after(598)));
        assert!(deadline.is_over(after(599)));
    }

    #[test]
    fn use_every_few_minutes_keeps_a_session_for_hours() {
        let mut deadline = Deadline::new(START);
        for minute in (4..240).step_by(4) {
            assert!(!deadline.is_over(after(minute * 60)), "{minute}");
            deadline.touch(after(minute * 60));
        }
    }

    #[test]
    fn a_late_report_of_older_use_takes_no_time_away() {
        let mut deadline = Deadline::new(START);
        deadline.touch(after(100));
        deadline.touch(after(40));
        assert_eq!(deadline.remaining(after(100)), IDLE);
    }
}
