use std::time::Duration;

const IDLE: Duration = Duration::from_mins(5);
const LONGEST: Duration = Duration::from_mins(15);

/// When a session ends. All times are measured since the machine started.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Deadline {
    started: Duration,
    active: Duration,
}

impl Deadline {
    pub(crate) fn new(now: Duration) -> Self {
        Self {
            started: now,
            active: now,
        }
    }

    pub(crate) fn touch(&mut self, now: Duration) {
        self.active = now;
    }

    pub(crate) fn is_over(&self, now: Duration) -> bool {
        now.saturating_sub(self.active) >= IDLE || now.saturating_sub(self.started) >= LONGEST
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
    fn activity_cannot_pass_fifteen_minutes() {
        let mut deadline = Deadline::new(START);
        for minute in 1..15 {
            deadline.touch(after(minute * 60));
        }
        assert!(!deadline.is_over(after(899)));
        assert!(deadline.is_over(after(900)));
    }
}
