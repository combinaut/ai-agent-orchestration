use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};
use walkdir::WalkDir;

#[derive(Debug, PartialEq, Eq)]
struct Item {
    mode: u32,
    target: Option<PathBuf>,
    digest: Option<String>,
    modified: Option<SystemTime>,
}

#[derive(Debug)]
pub(super) struct Tree(BTreeMap<PathBuf, Item>);

impl Tree {
    pub(super) fn capture(home: &Path, times: bool, volatile: &[&str]) -> Self {
        let mut files = BTreeMap::new();
        let excluded: Vec<_> = volatile.iter().map(|name| home.join(name)).collect();
        let entries = WalkDir::new(home)
            .into_iter()
            .filter_entry(|entry| !excluded.iter().any(|path| path == entry.path()));
        for entry in entries {
            let entry = entry.unwrap();
            let path = entry.path();
            let meta = entry.metadata().unwrap();
            let stable = !excluded.iter().any(|p| p.parent() == Some(path));
            let item = Item {
                mode: meta.mode(),
                target: meta.is_symlink().then(|| fs::read_link(path).unwrap()),
                digest: meta
                    .is_file()
                    .then(|| hex::encode(Sha256::digest(fs::read(path).unwrap()))),
                modified: (times && stable).then(|| meta.modified().unwrap()),
            };
            files.insert(path.strip_prefix(home).unwrap().to_owned(), item);
        }
        Self(files)
    }

    pub(super) fn compare(&self, current: &Self) {
        let changed: Vec<_> = self
            .0
            .keys()
            .chain(current.0.keys().filter(|p| !self.0.contains_key(*p)))
            .filter(|path| self.0.get(*path) != current.0.get(*path))
            .collect();
        assert_eq!(changed, Vec::<&PathBuf>::new());
    }
}
