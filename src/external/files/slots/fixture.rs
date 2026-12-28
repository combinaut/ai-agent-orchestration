use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

use super::{LockAttempt, SlotFolder};
use crate::domain::slots::SlotError;
use crate::external::machine::Machine;

pub(super) const DEAD: &str = "999999999";

pub(super) struct Folder {
    pub(super) files: SlotFolder,
    pub(super) dir: TempDir,
}

impl Folder {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let files = SlotFolder::new(dir.path().to_owned());
        Self { files, dir }
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub(super) fn add_lock(&self, pid: &str) {
        fs::create_dir(self.path(".lock")).unwrap();
        fs::write(self.path(".lock/pid"), pid).unwrap();
        fs::write(self.path(".lock/started"), "1\n").unwrap();
    }

    pub(super) fn lock_after(&self, age: Duration) -> Result<LockAttempt, SlotError> {
        self.files.try_lock(SystemTime::now() + age, &Machine)
    }

    pub(super) fn is_locked_after(&self, age: Duration) -> bool {
        matches!(self.lock_after(age), Ok(LockAttempt::Busy))
    }
}
