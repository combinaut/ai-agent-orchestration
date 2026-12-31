use rustix::fs::{Mode, OFlags};
use std::{
    fs::{self, DirBuilder, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const PRIVATE_FILE: u32 = 0o600;
const PRIVATE_FOLDER: u32 = 0o700;

#[derive(PartialEq, Eq)]
pub(super) struct Identity {
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Identity {
    fn of(meta: &Metadata) -> Self {
        Self {
            inode: meta.ino(),
            size: meta.size(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

/// A folder that only its owner can open, holding files that only their owner can open.
#[derive(Clone)]
pub(super) struct Folder(PathBuf);

fn refuse(path: &Path, reason: &str) -> io::Error {
    io::Error::other(format!("{}: {reason}", path.display()))
}

fn private(path: &Path, meta: &Metadata) -> io::Result<()> {
    if meta.uid() != rustix::process::geteuid().as_raw() {
        return Err(refuse(path, "belongs to another user"));
    }
    if meta.mode() & 0o077 != 0 {
        return Err(refuse(path, "other users have access"));
    }
    Ok(())
}

impl Folder {
    pub(super) fn open(path: PathBuf) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        match DirBuilder::new().mode(PRIVATE_FOLDER).create(&path) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        let meta = path.symlink_metadata()?;
        if !meta.is_dir() {
            return Err(refuse(&path, "is not a folder"));
        }
        private(&path, &meta)?;
        Ok(Self(path))
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn file(&self, name: &str, flags: OFlags) -> io::Result<File> {
        let path = self.path(name);
        let flags = flags | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW;
        let mode = Mode::RUSR | Mode::WUSR;
        let file = File::from(rustix::fs::open(&path, flags, mode)?);
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(refuse(&path, "is not a regular file"));
        }
        private(&path, &meta)?;
        Ok(file)
    }

    pub(super) fn open_or_create(&self, name: &str) -> io::Result<File> {
        self.file(name, OFlags::RDWR | OFlags::CREATE)
    }

    /// Returns `None` for a missing file.
    pub(super) fn read(&self, name: &str, limit: u64) -> io::Result<Option<Vec<u8>>> {
        let file = match self.file(name, OFlags::RDONLY) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            file => file?,
        };
        let mut bytes = Vec::new();
        file.take(limit + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(refuse(&self.path(name), "is too large"));
        }
        Ok(Some(bytes))
    }

    /// Returns `None` for a missing file.
    pub(super) fn identity(&self, name: &str) -> io::Result<Option<Identity>> {
        match self.path(name).symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            meta => Ok(Some(Identity::of(&meta?))),
        }
    }

    /// The caller holds the lock of the file, so one temporary name is enough.
    pub(super) fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let staged = self.path(&format!("{name}.tmp"));
        crate::external::publish::remove_if_exists(&staged)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE)
            .open(&staged)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&staged, self.path(name))?;
        File::open(&self.0)?.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn mode(path: &Path) -> u32 {
        path.metadata().unwrap().mode() & 0o777
    }

    fn share(path: &Path) {
        fs::set_permissions(path, fs::Permissions::from_mode(0o750)).unwrap();
    }

    #[test]
    fn folder_and_files_are_private() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path().join("state/remote")).unwrap();
        folder.replace("a", b"text").unwrap();
        folder.open_or_create("b").unwrap();
        assert_eq!(mode(&folder.0), 0o700);
        assert_eq!(mode(&folder.path("a")), 0o600);
        assert_eq!(mode(&folder.path("b")), 0o600);
        assert_eq!(folder.read("a", 4).unwrap().unwrap(), b"text");
        assert!(folder.read("missing", 4).unwrap().is_none());
    }

    #[test]
    fn shared_or_linked_folder_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let (real, link) = (home.path().join("real"), home.path().join("link"));
        Folder::open(real.clone()).unwrap();
        symlink(&real, &link).unwrap();
        assert!(Folder::open(link).is_err());
        share(&real);
        assert!(Folder::open(real).is_err());
    }

    #[test]
    fn shared_linked_or_large_file_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path().join("remote")).unwrap();
        folder.replace("a", b"text").unwrap();
        assert!(folder.read("a", 3).is_err());
        symlink(folder.path("a"), folder.path("link")).unwrap();
        assert!(folder.read("link", 9).is_err());
        assert!(folder.open_or_create("link").is_err());
        share(&folder.path("a"));
        assert!(folder.read("a", 9).is_err());
    }
}
