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
    pub(super) fn discover(root: &Path, home: &Path) -> Option<(Self, bool)> {
        let raw = git(
            root,
            &["config", "--includes", "--show-origin", "--null", "--list"],
        )?;
        Self::parse(root, home, &raw)
    }

    fn parse(root: &Path, home: &Path, raw: &str) -> Option<(Self, bool)> {
        let mut has_remote = false;
        if raw.contains('\u{fffd}') {
            return None;
        }
        let mut fields = raw.split_terminator('\0');
        let mut paths = BTreeSet::new();
        while let Some(origin) = fields.next() {
            let file = root.join(origin.strip_prefix("file:")?);
            let entry = fields.next()?;
            has_remote |= entry
                .split('\n')
                .next()
                .and_then(|key| key.strip_prefix("remote."))
                .is_some_and(|key| key.contains('.'));
            if let Some(path) = include(&file, home, entry).ok()? {
                paths.insert(path);
            }
            paths.insert(file);
            if paths.len() > MAX_FILES {
                return None;
            }
        }
        Some((Self::capture(paths)?, has_remote))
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

fn config_dir(home: &Path, base: Option<std::ffi::OsString>) -> PathBuf {
    base.filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from)
}

pub(super) fn defaults(home: &Path) -> [PathBuf; 4] {
    let xdg = config_dir(home, env::var_os("XDG_CONFIG_HOME"));
    [
        home.join(".gitconfig"),
        xdg.join("git/config"),
        "/etc/gitconfig".into(),
        "/opt/homebrew/etc/gitconfig".into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    #[test]
    fn file_limit_applies_to_discovery_and_validation() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let mut raw = String::new();
        for n in 0..64 {
            write!(raw, "file:{n}\0core.bare\nfalse\0").unwrap();
        }
        let (files, remote) = Inputs::parse(root, root, &raw).unwrap();
        assert!(!remote);
        assert_eq!(files.files.len(), 64);
        assert!(files.valid());
        raw.push_str("file:64\0core.bare\nfalse\0");
        assert!(Inputs::parse(root, root, &raw).is_none());
        let mut extra = files.files;
        extra.insert(root.join("64"));
        assert!(Inputs::capture(extra).is_none());
    }

    #[test]
    fn git_keys_and_include_paths() {
        let root = Path::new("/tmp");
        let raw = "file:config\0remote.pushdefault\nupstream.test\0";
        assert!(!Inputs::parse(root, root, raw).unwrap().1);
        let file = Path::new("/repo/config");
        let home = Path::new("/home/test");
        let resolve = |entry| include(file, home, entry);
        assert_eq!(
            resolve("include.path\nlocal"),
            Ok(Some("/repo/local".into()))
        );
        assert_eq!(
            resolve("includeif.onbranch:main.path\n~/cfg"),
            Ok(Some(home.join("cfg")))
        );
        assert_eq!(resolve("includeif.foo.other\nlocal"), Ok(None));
        assert_eq!(resolve("core.path\nlocal"), Ok(None));
        assert!(resolve("include.path\n~user/config").is_err());
        assert!(resolve("include.path\n").is_err());
    }

    #[test]
    fn invalid_metadata_disables_caching() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("file");
        fs::write(&file, "").unwrap();
        assert!(Inputs::capture([file.join("bad")].into()).is_none());
    }

    #[test]
    fn default_config_locations() {
        let home = Path::new("/home/test");
        let paths = defaults(home);
        assert_eq!(config_dir(home, Some("".into())), home.join(".config"));
        assert_eq!(config_dir(home, Some("/cfg".into())), Path::new("/cfg"));
        let base = env::var_os("XDG_CONFIG_HOME").unwrap_or_default();
        let xdg = if base.is_empty() {
            home.join(".config")
        } else {
            PathBuf::from(base)
        };
        assert_eq!(paths[0], home.join(".gitconfig"));
        assert_eq!(paths[1], xdg.join("git/config"));
        assert_eq!(paths[2], Path::new("/etc/gitconfig"));
        assert_eq!(paths[3], Path::new("/opt/homebrew/etc/gitconfig"));
    }
}
