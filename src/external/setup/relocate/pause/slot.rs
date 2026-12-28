use super::{Error, Path, Pid, fs, test_kill_process};
use crate::external::setup::is_endpoint;

fn busy(path: &Path) -> Result<bool, Error> {
    let meta = match path.metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        result => result?,
    };
    if is_endpoint(&meta) {
        return Ok(false);
    }
    let text = match fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        result => result?,
    };
    let pid = text
        .split_whitespace()
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|&p| p > 0)
        .and_then(Pid::from_raw);
    Ok(pid.is_some_and(|p| test_kill_process(p) != Err(rustix::io::Errno::SRCH)))
}

pub(super) fn idle(path: &Path) -> Result<(), Error> {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(3);
    while busy(path)? {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::Refused(format!(
                "pause the writer at {} and rerun setup",
                path.display()
            )));
        }
        std::thread::sleep(left.min(Duration::from_millis(50)));
    }
    Ok(())
}

#[test]
fn slot_writer_releases_lock_during_setup() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("pid");
    fs::write(&path, std::process::id().to_string()).unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let writer = path.clone();
    let task = std::thread::spawn(move || {
        let _ = rx.recv_timeout(std::time::Duration::from_millis(100));
        fs::remove_file(writer).unwrap();
    });
    let result = idle(&path);
    drop(tx);
    task.join().unwrap();
    result.unwrap();
}
