use super::DeviceId;
use std::{collections::HashMap, time::Duration};

/// Counts uses in a span of time. All times are measured since the machine started.
pub(crate) struct Window {
    start: Duration,
    used: u8,
    limit: u8,
    span: Duration,
}

impl Window {
    pub(crate) fn new(limit: u8, seconds: u64) -> Self {
        Self {
            start: Duration::ZERO,
            used: 0,
            limit,
            span: Duration::from_secs(seconds),
        }
    }

    pub(crate) fn allow(&mut self, now: Duration) -> bool {
        if now.saturating_sub(self.start) >= self.span {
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

fn five_per_quarter_hour() -> Window {
    Window::new(5, 900)
}

/// Sign-in tries since the last success, per device. Unknown keys share one count.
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
    pub(crate) fn allow(&mut self, device: Option<DeviceId>, now: Duration) -> bool {
        let window = match device {
            Some(id) => self.devices.entry(id).or_insert_with(five_per_quarter_hour),
            None => &mut self.unknown,
        };
        window.allow(now)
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
    fn tries_count_per_device() {
        let mut tries = Tries::default();
        let now = Duration::from_secs(1000);
        let [first, second] = [1, 2].map(|n| Some(DeviceId::from_random([n; 16])));
        for bucket in [first, None] {
            let allowed = (0..10).filter(|_| tries.allow(bucket, now));
            assert_eq!(allowed.count(), 5);
        }
        assert!(tries.allow(second, now));
        assert!(tries.allow(first, now + Duration::from_mins(15)));
    }
}
