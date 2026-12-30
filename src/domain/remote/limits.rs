use std::time::{Duration, Instant};

pub(crate) struct Window {
    start: Instant,
    used: u8,
    limit: u8,
    span: Duration,
}

impl Window {
    pub(crate) fn new(limit: u8, seconds: u64) -> Self {
        Self {
            start: Instant::now(),
            used: 0,
            limit,
            span: Duration::from_secs(seconds),
        }
    }

    pub(crate) fn allow(&mut self, now: Instant) -> bool {
        if now.duration_since(self.start) >= self.span {
            self.start = now;
            self.used = 0;
        }
        if self.used >= self.limit {
            return false;
        }
        self.used += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_recovers_at_boundary() {
        let mut rate = Window::new(20, 60);
        let now = Instant::now();
        for n in 0..40 {
            assert_eq!(rate.allow(now), n < 20);
        }
        assert!(rate.allow(now + Duration::from_secs(60)));
    }
}
