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
}
