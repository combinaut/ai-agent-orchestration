use std::{
    fs::{self, File},
    io,
    time::{Duration, Instant},
};

pub(super) fn until(
    file: &File,
    deadline: Instant,
    interval: Duration,
    cancelled: impl Fn() -> bool,
) -> io::Result<()> {
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(fs::TryLockError::Error(e)) => return Err(e),
            Err(fs::TryLockError::WouldBlock) => (),
        }
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(left.min(interval));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retries_on_release() {
        let owner = tempfile::NamedTempFile::new().unwrap();
        let writer = owner.reopen().unwrap();
        owner.as_file().lock().unwrap();
        until(
            &writer,
            Instant::now() + Duration::from_secs(1),
            Duration::ZERO,
            || {
                owner.as_file().unlock().unwrap();
                false
            },
        )
        .unwrap();
        assert!(matches!(
            owner.as_file().try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
    }
}
