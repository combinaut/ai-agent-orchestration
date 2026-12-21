use super::{Path, git};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, env, fs, io, os::unix::fs::MetadataExt, path::PathBuf};

const MAX_FILES: usize = 64;

#[derive(Serialize, Deserialize, PartialEq)]
pub(super) struct Inputs {
    files: BTreeSet<PathBuf>,
    stamp: [u8; 32],
}

impl Inputs {
    pub(super) fn discover(root: &Path, home: &Path) -> Option<Self> {
        let raw = git(
            root,
            &["config", "--includes", "--show-origin", "--null", "--list"],
        )?;
        if raw.contains('\u{fffd}') {
            return None;
        }
        let mut fields = raw.split_terminator('\0');
        let mut paths = BTreeSet::new();
        while let Some(origin) = fields.next() {
            let file = root.join(origin.strip_prefix("file:")?);
            let entry = fields.next()?;
            if let Some(path) = include(&file, home, entry).ok()? {
                paths.insert(path);
            }
            paths.insert(file);
            if paths.len() > MAX_FILES {
                return None;
            }
        }
        Self::capture(paths)
    }

    pub(super) fn capture(files: BTreeSet<PathBuf>) -> Option<Self> {
        let stamp = fingerprint(&files)?;
        Some(Self { files, stamp })
    }

    pub(super) fn valid(&self) -> bool {
        fingerprint(&self.files) == Some(self.stamp)
    }
}

fn include(file: &Path, home: &Path, entry: &str) -> Result<Option<PathBuf>, ()> {
    let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
    if key != "include.path"
        && !(key.starts_with("includeif.") && key.rsplit('.').next() == Some("path"))
    {
        return Ok(None);
    }
    if let Some(rest) = value.strip_prefix("~/") {
        return Ok(Some(home.join(rest)));
    }
    if value.starts_with(['~', '%']) || value.is_empty() {
        return Err(());
    }
    Ok(Some(file.parent().ok_or(())?.join(value)))
}

fn fingerprint(files: &BTreeSet<PathBuf>) -> Option<[u8; 32]> {
    if files.len() > MAX_FILES {
        return None;
    }
    let mut hash = Sha256::new();
    for path in files {
        update(&mut hash, path)?;
    }
    Some(hash.finalize().into())
}

fn update(hash: &mut Sha256, path: &Path) -> Option<()> {
    hash.update(path.as_os_str().as_encoded_bytes());
    hash.update([0]);
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Some(()),
        Err(_) => return None,
    };
    hash.update(meta.dev().to_le_bytes());
    hash.update(meta.ino().to_le_bytes());
    hash.update(meta.ctime().to_le_bytes());
    hash.update(meta.ctime_nsec().to_le_bytes());
    hash.update(meta.mtime().to_le_bytes());
    hash.update(meta.mtime_nsec().to_le_bytes());
    hash.update(meta.len().to_le_bytes());
    Some(())
}

pub(super) fn defaults(home: &Path) -> [PathBuf; 4] {
    let xdg = env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from);
    [
        home.join(".gitconfig"),
        xdg.join("git/config"),
        "/etc/gitconfig".into(),
        "/opt/homebrew/etc/gitconfig".into(),
    ]
}
