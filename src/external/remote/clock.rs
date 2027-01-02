use rustix::time::{ClockId, clock_gettime};
use std::time::{Duration, SystemTime};
use time::OffsetDateTime;

#[cfg(target_os = "macos")]
const CLOCK: ClockId = ClockId::Monotonic;
#[cfg(not(target_os = "macos"))]
const CLOCK: ClockId = ClockId::Boottime;

/// The time since the machine started, including the time it slept.
pub(super) fn now() -> Duration {
    let uptime = Duration::try_from(clock_gettime(CLOCK)).unwrap_or_default();
    #[cfg(test)]
    let uptime = uptime + tests::AHEAD;
    uptime
}

/// Seconds of the calendar clock.
pub(super) fn since_1970() -> u64 {
    let elapsed = SystemTime::UNIX_EPOCH.elapsed();
    elapsed.unwrap_or_default().as_secs()
}

/// Seconds of the calendar clock as a date and time in UTC.
pub(super) fn utc(since_1970: u64) -> OffsetDateTime {
    let seconds = i64::try_from(since_1970).ok();
    let time = seconds.and_then(|seconds| OffsetDateTime::from_unix_timestamp(seconds).ok());
    time.unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

pub(super) fn seconds() -> i64 {
    i64::try_from(since_1970()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests can age a session by up to this long at any uptime.
    pub(super) const AHEAD: Duration = Duration::from_hours(1);

    #[cfg(target_os = "macos")]
    fn since_boot() -> f64 {
        let boot = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", "kern.boottime"])
            .output()
            .unwrap();
        let text = String::from_utf8(boot.stdout).unwrap();
        let seconds = text.split(['=', ',']).nth(1).unwrap().trim();
        let elapsed = SystemTime::UNIX_EPOCH.elapsed().unwrap();
        elapsed.as_secs_f64() - seconds.parse::<f64>().unwrap()
    }

    #[cfg(not(target_os = "macos"))]
    fn since_boot() -> f64 {
        let text = std::fs::read_to_string("/proc/uptime").unwrap();
        text.split(' ').next().unwrap().parse().unwrap()
    }

    #[test]
    fn sleep_counts() {
        let uptime = now().checked_sub(AHEAD).unwrap();
        assert!((uptime.as_secs_f64() - since_boot()).abs() < 5.0);
    }
}
