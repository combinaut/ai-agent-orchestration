use super::{Error, apply, fs, machine};
use std::os::unix::fs::{DirBuilderExt, symlink};
use std::path::Path;
use std::path::PathBuf;

pub(super) fn pending(layout: &super::super::Layout) -> Result<bool, Error> {
    let journal = layout.orch.join("setup/journal");
    Ok(layout.claude().join(".orch-install.lock").is_symlink()
        || layout.orch.join("setup/install.lock").is_symlink()
        || journal.join("monitor").try_exists()?
        || journal.join("restart").try_exists()?)
}

pub(in crate::external::setup) struct Lock(PathBuf);
impl Lock {
    pub(in crate::external::setup) fn acquire(path: PathBuf) -> Result<Self, Error> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(apply::parent(&path)?)?;
        let owner = std::process::id().to_string();
        match symlink(&owner, &path) {
            Ok(()) => return Ok(Self(path)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
        let reclaim = path.with_added_extension("reclaim");
        fs::create_dir(&reclaim).map_err(|e| {
            Error::Refused(format!(
                "cannot reclaim {}: {e}. If no installer is running, remove {} and {}",
                path.display(),
                path.display(),
                reclaim.display()
            ))
        })?;
        let result = Self::take_over(path, &owner);
        fs::remove_dir(reclaim)?;
        result
    }

    fn take_over(path: PathBuf, owner: &str) -> Result<Self, Error> {
        let stale = fs::read_link(&path).ok();
        if let Some(pid) = machine::lock(&path)? {
            return Err(Error::Refused(super::Facts::locked(pid)));
        }
        Self::replace(path, owner, stale)
    }

    fn replace(path: PathBuf, owner: &str, stale: Option<PathBuf>) -> Result<Self, Error> {
        if let Some(pid) = stale
            && fs::read_link(&path)? == pid
        {
            fs::remove_file(&path)?;
        }
        symlink(owner, &path)?;
        Ok(Self(path))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        if fs::read_link(&self.0).is_ok_and(|p| p == Path::new(&std::process::id().to_string())) {
            let _ = fs::remove_file(&self.0);
        }
    }
}

#[test]
fn stale_owner_can_only_be_replaced_inside_reclaim() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(".orch-install.lock");
    let reclaim = root.path().join(".orch-install.lock.reclaim");
    symlink("0", &path).unwrap();
    fs::create_dir(&reclaim).unwrap();
    assert!(Lock::acquire(path.clone()).is_err());
    assert_eq!(fs::read_link(&path).unwrap(), Path::new("0"));
    fs::remove_dir(&reclaim).unwrap();
    let guard = Lock::acquire(path.clone()).unwrap();
    assert!(!reclaim.exists());
    assert!(Lock::acquire(path.clone()).is_err());
    assert!(path.is_symlink());
    drop(guard);
    assert!(!path.is_symlink());
}

#[test]
fn changed_owner_keeps_the_lock() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("install.lock");
    symlink("2", &path).unwrap();
    assert!(Lock::replace(path.clone(), "3", Some("1".into())).is_err());
    assert_eq!(fs::read_link(path).unwrap(), Path::new("2"));
}
