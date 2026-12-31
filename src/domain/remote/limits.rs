use super::DeviceId;
use std::{collections::HashMap, time::Duration};

/// The answer to one use of a limited thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Try {
    Allowed,
    FirstRefused,
    Refused,
}

/// Counts uses in a span of time that starts with the first use. All times are measured since the machine started.
pub(crate) struct Window {
    start: Option<Duration>,
    used: u8,
    limit: u8,
    span: Duration,
}

impl Window {
    pub(crate) fn new(limit: u8, seconds: u64) -> Self {
        Self {
            start: None,
            used: 0,
            limit,
            span: Duration::from_secs(seconds),
        }
    }

    pub(crate) fn allow(&mut self, now: Duration) -> bool {
        self.count(now) == Try::Allowed
    }

    pub(crate) fn count(&mut self, now: Duration) -> Try {
        let is_over = |start| now.saturating_sub(start) >= self.span;
        if self.start.is_none_or(is_over) {
            self.start = Some(now);
            self.used = 0;
        }
        if self.used >= self.limit {
            let first = self.used == self.limit;
            self.used = self.limit + 1;
            return if first {
                Try::FirstRefused
            } else {
                Try::Refused
            };
        }
        self.used += 1;
        Try::Allowed
    }
}

fn five_per_quarter_hour() -> Window {
    Window::new(5, 900)
}

/// Sign-in tries per device, until a success or the end of the 15 minutes. Unknown keys share one count.
pub(crate) struct Tries {
    devices: HashMap<DeviceId, Window>,
    unknown: Window,
}

impl Default for Tries {
    fn default() -> Self {
        Self {
            devices: HashMap::new(),
            unknown: five_per_quarter_hour(),
        }
    }
}

impl Tries {
    pub(crate) fn count(&mut self, device: Option<DeviceId>, now: Duration) -> Try {
        let window = match device {
            Some(id) => self.devices.entry(id).or_insert_with(five_per_quarter_hour),
            None => &mut self.unknown,
        };
        window.count(now)
    }

    pub(crate) fn forget(&mut self, device: DeviceId) {
        self.devices.remove(&device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_recovers_at_boundary() {
        let mut rate = Window::new(20, 60);
        let now = Duration::from_secs(1000);
        for n in 0..40 {
            assert_eq!(rate.allow(now), n < 20);
        }
        assert!(rate.allow(now + Duration::from_secs(60)));
    }

    #[test]
    fn a_span_starts_with_the_first_use() {
        let mut window = Window::new(1, 900);
        for (seconds, allowed) in [(890, true), (900, false), (1789, false), (1790, true)] {
            let now = Duration::from_secs(seconds);
            assert_eq!(window.allow(now), allowed, "{seconds}");
        }
    }

    #[test]
    fn one_refusal_per_span_is_the_first() {
        let mut rate = Window::new(1, 60);
        for start in [1000, 1060] {
            let now = Duration::from_secs(start);
            let answers = [(); 4].map(|()| rate.count(now));
            let expected = [Try::Allowed, Try::FirstRefused, Try::Refused, Try::Refused];
            assert_eq!(answers, expected);
        }
    }

    #[test]
    fn tries_count_per_device() {
        let mut tries = Tries::default();
        let now = Duration::from_secs(1000);
        let [first, second] = [1, 2].map(|n| Some(DeviceId::from_random([n; 16])));
        for bucket in [first, None] {
            let allowed = (0..10).filter(|_| tries.count(bucket, now) == Try::Allowed);
            assert_eq!(allowed.count(), 5);
        }
        assert_eq!(tries.count(second, now), Try::Allowed);
        let later = now + Duration::from_mins(15);
        assert_eq!(tries.count(first, later), Try::Allowed);
    }
}
