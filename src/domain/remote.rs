use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

pub(crate) struct Pairing {
    code: Option<String>,
    expires: Instant,
    attempts: u8,
}

impl Pairing {
    pub(crate) fn new(code: String, now: Instant) -> Self {
        Self {
            code: Some(code),
            expires: now + Duration::from_secs(300),
            attempts: 5,
        }
    }

    pub(crate) fn redeem(&mut self, input: &str, now: Instant) -> bool {
        let Some(code) = &self.code else { return false };
        if now >= self.expires || self.attempts == 0 {
            return false;
        }
        self.attempts -= 1;
        if !bool::from(code.as_bytes().ct_eq(input.as_bytes())) {
            return false;
        }
        self.code = None;
        true
    }
}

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
    fn wrong_code_fails() {
        let now = Instant::now();
        assert!(!Pairing::new("a".into(), now).redeem("b", now));
    }

    #[test]
    fn code_is_single_use() {
        let now = Instant::now();
        let mut pairing = Pairing::new("a".into(), now);
        assert!(pairing.redeem("a", now));
        assert!(!pairing.redeem("a", now));
    }

    #[test]
    fn expired_code_fails() {
        let now = Instant::now();
        assert!(!Pairing::new("a".into(), now).redeem("a", now + Duration::from_secs(300)));
    }

    #[test]
    fn five_failures_lock_pairing() {
        let now = Instant::now();
        let mut pairing = Pairing::new("a".into(), now);
        for _ in 0..5 {
            assert!(!pairing.redeem("b", now));
        }
        assert!(!pairing.redeem("a", now));
    }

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
