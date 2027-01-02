#[derive(Default)]
pub(super) enum Reading<T> {
    Live(T),
    Stale {
        last: T,
        since: u64,
    },
    Unavailable(u64),
    #[default]
    Initial,
}

impl<T> Reading<T> {
    pub(super) fn last(&self) -> Option<&T> {
        match self {
            Self::Live(last) | Self::Stale { last, .. } => Some(last),
            Self::Initial | Self::Unavailable(_) => None,
        }
    }

    pub(super) fn update(
        &mut self,
        value: Option<T>,
        name: &'static str,
        now: u64,
        failures: &mut Vec<(&'static str, u64)>,
    ) -> Option<&T> {
        if let Some(value) = value {
            *self = Self::Live(value);
        } else {
            *self = match std::mem::take(self) {
                Self::Live(last) => Self::Stale { last, since: now },
                Self::Initial => Self::Unavailable(now),
                previous => previous,
            };
        }
        match self {
            Self::Live(value) => Some(value),
            Self::Stale { last, since } => {
                failures.push((name, *since));
                Some(last)
            }
            Self::Unavailable(since) => {
                failures.push((name, *since));
                None
            }
            Self::Initial => None,
        }
    }
}
use std::{
    fs,
    io::{self, Read},
    path::Path,
    time::UNIX_EPOCH,
};

pub(super) fn open(path: &Path, max: u64) -> io::Result<(fs::File, fs::Metadata)> {
    use rustix::fs::{Mode, OFlags};
    let fd = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let file = fs::File::from(fd);
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((file, meta))
}
pub(super) fn bytes(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let (file, meta) = open(path, max)?;
    let mut data = Vec::new();
    file.take(max + 1).read_to_end(&mut data)?;
    if data.len() as u64 != meta.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(data)
}
pub(super) fn heartbeat(path: &Path) -> Option<u64> {
    let (_, meta) = open(path, 0).ok()?;
    Some(
        meta.modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_secs(),
    )
}
pub(super) fn heartbeat_at(path: &Path, now: u64) -> Option<u64> {
    heartbeat(path)
        .filter(|&stamp| stamp <= now.saturating_add(2))
        .map(|stamp| stamp.min(now))
}

#[cfg(test)]
pub(super) fn setup_home() -> (tempfile::TempDir, crate::paths::Paths) {
    use crate::paths::Paths;
    let root = tempfile::tempdir().unwrap();
    let home = root.path().as_os_str().to_os_string();
    let paths = Paths::resolve(|k| (k == "HOME").then(|| home.clone())).unwrap();
    fs::create_dir_all(paths.orch.state("watchers")).unwrap();
    (root, paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};

    #[test]
    fn file_limits_refuse_partial_inputs_and_recover() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("reading");
        assert!(bytes(&file, 8).is_err());
        let socket = UnixListener::bind(&file).unwrap();
        assert!(bytes(&file, 8).is_err());
        drop(socket);
        fs::remove_file(&file).unwrap();
        fs::write(&file, b"123456789").unwrap();
        assert!(bytes(&file, 8).is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(bytes(&file, 9).is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(bytes(&file, 9).unwrap(), b"123456789");
        assert!(heartbeat(&file).is_none());
        fs::write(&file, b"").unwrap();
        assert!(heartbeat(&file).is_some());
    }
}
