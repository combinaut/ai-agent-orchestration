use super::files::remove_managed_file;
use super::{Error, Lock, Path, PathBuf, Plan, Record, fs, paths, required_home};
use std::os::unix::fs::DirBuilderExt;

const PREFIX: &str = "orch-after-";

impl Plan {
    pub(super) fn archive(&mut self) -> Result<PathBuf, Error> {
        let saved = self
            .record
            .saved
            .get_or_insert_with(|| {
                self.home
                    .join(format!("{PREFIX}{:016x}", fastrand::u64(..)))
            })
            .clone();
        if saved.parent() != Some(&self.home) || !archive_name(&saved) || saved.is_symlink() {
            return Err(Error::Refused(format!(
                "Check the archive at {}.",
                saved.display()
            )));
        }
        self.record.save_at(&self.root)?;
        if !saved.try_exists()? {
            fs::DirBuilder::new().mode(0o700).create(&saved)?;
        }
        if saved.join("orch").symlink_metadata().is_ok()
            || saved.join("files").is_symlink()
            || saved.join("pending").is_symlink()
        {
            return Err(Error::Refused(format!(
                "Check the archive at {}.",
                saved.display()
            )));
        }
        Ok(saved)
    }

    pub(crate) fn finish_archive() -> Result<Option<PathBuf>, Error> {
        let home = required_home()?;
        let root = paths::orch(&home)?;
        if root != home.join(".orch") || root.try_exists()? {
            return Ok(None);
        }
        for entry in fs::read_dir(&home)? {
            let saved = entry?.path();
            if !archive_name(&saved) || saved.is_symlink() {
                continue;
            }
            let moved = saved.join("orch");
            let lock = moved.join("setup/install.lock");
            if !lock.is_symlink() {
                continue;
            }
            let record = Record::load(&moved)?;
            if record.saved.as_ref() != Some(&saved) {
                continue;
            }
            let _lock = Lock::acquire(lock)?;
            finish_binary(&home, &record)?;
            return Ok(Some(saved));
        }
        Ok(None)
    }
}

fn archive_name(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|s| s.starts_with(PREFIX))
}

fn finish_binary(home: &Path, record: &Record) -> Result<(), Error> {
    let bin = home.join(".local/bin/orch");
    let Some(hash) = record.files.get(&bin) else {
        return Ok(());
    };
    let mut kept = Vec::new();
    remove_managed_file(&bin, hash, &mut kept)?;
    if bin.is_symlink() || bin.try_exists()? {
        return Err(Error::Refused(kept.join(" ")));
    }
    Ok(())
}
