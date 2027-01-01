use super::{BUSY, DeviceId, Duration, Instant, Result};
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::external::remote::chat) struct HistoryRate(HashMap<DeviceId, Instant>);

impl HistoryRate {
    pub(super) fn admit(&mut self, device: DeviceId, now: Instant) -> Result<()> {
        self.0.retain(|_, until| *until > now);
        if self.0.len() >= 8 && !self.0.contains_key(&device) {
            return Err(BUSY);
        }
        let until = self.0.entry(device).or_insert(now);
        if *until > now + Duration::from_secs(3) {
            return Err(BUSY);
        }
        *until += Duration::from_secs(1);
        Ok(())
    }
}

#[test]
fn eight_bursts_refill_one_request_each_second() {
    let now = Instant::now();
    let mut rate = HistoryRate::default();
    for i in 0..8 {
        let device = DeviceId::from_random([i; 16]);
        assert!((0..4).all(|_| rate.admit(device, now).is_ok()));
        assert_eq!(
            rate.admit(device, now + Duration::from_millis(999)),
            Err(BUSY)
        );
    }
    let ninth = DeviceId::from_random([8; 16]);
    assert_eq!(rate.admit(ninth, now), Err(BUSY));
    let next = now + Duration::from_secs(1);
    for i in 0..8 {
        let device = DeviceId::from_random([i; 16]);
        rate.admit(device, next).unwrap();
        assert_eq!(rate.admit(device, next), Err(BUSY));
    }
    rate.admit(ninth, now + Duration::from_secs(5)).unwrap();
}
