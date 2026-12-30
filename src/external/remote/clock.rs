use rustix::time::{ClockId, clock_gettime};
use std::time::{Duration, SystemTime};

#[cfg(target_os = "macos")]
const CLOCK: ClockId = ClockId::Monotonic;
#[cfg(not(target_os = "macos"))]
const CLOCK: ClockId = ClockId::Boottime;

/// The time since the machine started, including the time it slept.
pub(super) fn now() -> Duration {
    Duration::try_from(clock_gettime(CLOCK)).unwrap_or_default()
}

/// Seconds of the calendar clock.
pub(super) fn since_1970() -> u64 {
    let elapsed = SystemTime::UNIX_EPOCH.elapsed();
    elapsed.unwrap_or_default().as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!((now().as_secs_f64() - since_boot()).abs() < 5.0);
    }
}
