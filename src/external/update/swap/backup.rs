use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub(super) struct Backup {
    pub(super) path: PathBuf,
    pub(super) marker: PathBuf,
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
        "{}:{}:{}\n",
        metadata.dev(),
        metadata.ino(),
        hex::encode(digest.finalize())
    ))
}

impl Backup {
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

fn slot(exe: &Path) -> io::Result<(Backup, bool)> {
    let mut free = None;
    for index in 0..1000 {
        let name = if index == 0 {
            "orch.previous".to_owned()
        } else {
            format!("orch.previous.{index}")
        };
        let entry = Backup {
            path: exe.with_file_name(&name),
            marker: exe.with_file_name(format!(".{name}.owner")),
        };
        if entry.owned() {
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

pub(super) fn reserve(exe: &Path) -> io::Result<Backup> {
    let (entry, owned) = slot(exe)?;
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
    Ok(entry)
}
