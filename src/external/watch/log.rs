use super::{Error, Mode, Path, Result};
use rustix::fs::{fstat, ftruncate};
use std::os::unix::fs::MetadataExt;

pub(crate) fn cap(root: &Path, mode: Mode) -> Result<()> {
    let name = match mode {
        Mode::Context => "producer",
        Mode::Inbox => "notifier",
        _ => mode.name(),
    };
    let path = root.join(format!("coordinator/watchers/prod-context/{name}.stderr"));
    let Ok(meta) = path.symlink_metadata() else {
        return Ok(());
    };
    let stderr = std::io::stderr();
    let fd = fstat(&stderr).map_err(std::io::Error::from)?;
    if !meta.is_file() || meta.dev() != fd.st_dev as u64 || meta.ino() != fd.st_ino {
        return Ok(());
    }
    let max = std::env::var("WATCHER_STDERR_MAX_BYTES")
        .ok()
        .map(|s| s.parse::<u64>())
        .transpose()
        .map_err(|_| {
            Error::Invalid("WATCHER_STDERR_MAX_BYTES must be a non-negative integer".into())
        })?
        .unwrap_or(1024 * 1024);
    if meta.len() >= max {
        ftruncate(stderr, 0).map_err(std::io::Error::from)?;
    }
    Ok(())
}
