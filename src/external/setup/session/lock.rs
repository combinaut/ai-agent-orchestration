use super::{Error, PathBuf, apply, fs, machine};
use std::os::unix::fs::symlink;
use std::path::Path;

pub(super) struct Lock(PathBuf);
impl Lock {
    pub(super) fn acquire(path: PathBuf) -> Result<Self, Error> {
        fs::create_dir_all(apply::parent(&path)?)?;
        if machine::lock(&path)?.is_some() {
            return Err(Error::Refused("another install is running".into()));
        }
        if path.is_symlink() {
            fs::remove_file(&path)?;
        }
        symlink(std::process::id().to_string(), &path)?;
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
