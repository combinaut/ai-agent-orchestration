use super::{Error, File, OpenOptionsExt, Path, Result, fs};
use crate::external::agents::lock::shared;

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
