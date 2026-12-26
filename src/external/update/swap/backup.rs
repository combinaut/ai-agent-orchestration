use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub(super) struct Backup {
    pub(super) path: PathBuf,
    marker: PathBuf,
}

fn fingerprint(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(format!(
        "orch-v2:{}:{}:{}\n",
        metadata.dev(),
        metadata.ino(),
        hex::encode(digest.finalize())
    ))
}

impl Backup {
    pub(super) fn restore(self, exe: &Path) -> io::Result<()> {
        let owned = self.owned();
        fs::rename(&self.path, exe)?;
        if owned {
            fs::remove_file(self.marker)?;
        }
        Ok(())
    }

    fn owned(&self) -> bool {
        let regular = |path: &Path| path.symlink_metadata().is_ok_and(|m| m.is_file());
        if !regular(&self.path) || !regular(&self.marker) {
            return false;
        }
        let mut record = String::new();
        File::open(&self.marker)
            .and_then(|file| file.take(128).read_to_string(&mut record))
            .is_ok()
            && fingerprint(&self.path).is_ok_and(|value| record == value)
    }
}

fn slot(exe: &Path, managed: bool) -> io::Result<(Backup, bool)> {
    let mut free = None;
    for index in 0..1000 {
        let entry = previous(exe, index);
        if managed && entry.owned() {
            return Ok((entry, true));
        }
        if free.is_none() && absent(&entry.path) && absent(&entry.marker) {
            free = Some(entry);
        }
    }
    free.map(|entry| (entry, false))
        .ok_or_else(|| io::Error::other("Could not reserve a backup path for orch."))
}

fn absent(path: &Path) -> bool {
    path.symlink_metadata()
        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

pub(super) fn reserve(exe: &Path) -> io::Result<(Backup, bool)> {
    let install = Backup {
        path: exe.to_owned(),
        marker: exe.with_file_name(".orch.installed"),
    };
    let managed = install.owned();
    let (entry, owned) = slot(exe, managed)?;
    if !managed {
        fs::hard_link(exe, &entry.path)?;
        return Ok((entry, false));
    }
    let record = fingerprint(exe)?;
    let marker = crate::external::publish::stage(&entry.marker, &record)?;
    if owned {
        let dir = tempfile::tempdir_in(
            exe.parent()
                .ok_or_else(|| io::Error::other("Missing installation directory"))?,
        )?;
        let staged = dir.path().join("previous");
        fs::hard_link(exe, &staged)?;
        fs::rename(staged, &entry.path)?;
        marker.persist(&entry.marker)?;
    } else {
        fs::hard_link(exe, &entry.path)?;
        marker.persist_noclobber(&entry.marker)?;
    }
    Ok((entry, true))
}

pub(super) fn mark_installed(exe: &Path) -> io::Result<()> {
    let path = exe.with_file_name(".orch.installed");
    let marker = crate::external::publish::stage(&path, &fingerprint(exe)?)?;
    if absent(&path) {
        marker.persist_noclobber(path)?;
    } else if path.symlink_metadata()?.is_file() {
        let mut prefix = [0; 8];
        if File::open(&path)?.read_exact(&mut prefix).is_ok() && &prefix == b"orch-v2:" {
            marker.persist(path)?;
        }
    }
    Ok(())
}

fn previous(exe: &Path, index: usize) -> Backup {
    let name = if index == 0 {
        "orch.previous".to_owned()
    } else {
        format!("orch.previous.{index}")
    };
    Backup {
        path: exe.with_file_name(&name),
        marker: exe.with_file_name(format!(".{name}.owner")),
    }
}

pub(crate) fn remove_backups(exe: &Path) -> io::Result<Vec<PathBuf>> {
    let mut kept = Vec::new();
    let install = Backup {
        path: exe.into(),
        marker: exe.with_file_name(".orch.installed"),
    };
    if install.owned() {
        fs::remove_file(install.marker)?;
    }
    for index in 0..1000 {
        let backup = previous(exe, index);
        if backup.owned() {
            fs::remove_file(backup.path)?;
            fs::remove_file(backup.marker)?;
        } else if backup.path.is_symlink() || backup.path.try_exists()? {
            kept.push(backup.path);
        }
    }
    Ok(kept)
}

#[test]
fn removal_keeps_unowned_and_changed_backups() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("orch");
    fs::write(&exe, "new").unwrap();
    mark_installed(&exe).unwrap();
    let original = previous(&exe, 0);
    fs::write(&original.path, "mine").unwrap();
    let (changed, _) = reserve(&exe).unwrap();
    fs::write(&changed.marker, "changed").unwrap();
    let (owned, _) = reserve(&exe).unwrap();
    assert_eq!(
        remove_backups(&exe).unwrap(),
        [original.path.clone(), changed.path.clone()]
    );
    assert!(!exe.with_file_name(".orch.installed").exists());
    assert!(!owned.path.exists() && !owned.marker.exists());
    assert!(changed.path.exists() && changed.marker.exists());
    assert!(original.path.exists());
}
