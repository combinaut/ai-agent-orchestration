use super::{Error, File, OpenOptionsExt, Path, Result, fs};
use crate::external::agents::lock::{shared, until};
use std::time::{Duration, Instant};

const BINDING_WAIT: Duration = Duration::from_secs(2);

pub(crate) fn lock(dir: &Path, name: &str) -> Result<File> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{name}.lock"));
    if matches!(name, "coordinator-feed" | ".answers") {
        return Ok(shared(&path)?);
    }
    let file = File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    if name == ".binding" {
        until(
            &file,
            Instant::now() + BINDING_WAIT,
            Duration::from_millis(20),
            || false,
        )
        .map_err(|e| Error::Invalid(format!("Cannot acquire binding lock: {e}")))?;
        return Ok(file);
    }
    file.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => {
            let article = if matches!(name, "answers" | "audit" | "inbox" | "update") {
                "an"
            } else {
                "a"
            };
            Error::Invalid(format!("{article} {name} watcher is already running"))
        }
        fs::TryLockError::Error(e) => Error::Invalid(format!("{name} lock: {e}")),
    })?;
    Ok(file)
}

#[test]
fn binding_lock_waits_for_release_and_times_out() {
    let dir = tempfile::tempdir().unwrap();
    let owner = lock(dir.path(), ".binding").unwrap();
    let start = Instant::now();
    let error = lock(dir.path(), ".binding").unwrap_err().to_string();
    assert!(start.elapsed() >= BINDING_WAIT);
    assert!(error.contains("binding lock") && !error.contains("watcher"));
    drop(owner);
    assert!(lock(dir.path(), ".binding").is_ok());
}
