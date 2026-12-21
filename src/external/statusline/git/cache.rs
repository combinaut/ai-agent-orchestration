use super::{Duration, Path, Repository, publish};
use crate::domain::statusline::web;
use sha2::{Digest, Sha256};
use std::{fs, io, path::PathBuf};
const TTL: Duration = Duration::from_secs(30);
struct Key {
    path: PathBuf,
    tag: [u8; 32],
}
impl Key {
    fn new(home: &Path, config: &Path, branch: &str) -> Self {
        let mut hash = Sha256::new();
        hash.update(config.as_os_str().as_encoded_bytes());
        hash.update([0]);
        hash.update(branch.as_bytes());
        for path in [
            config.to_owned(),
            home.join(".gitconfig"),
            home.join(".config/git/config"),
            PathBuf::from("/etc/gitconfig"),
        ] {
            hash.update([0]);
            if let Some(stamp) = super::super::stamp(&path) {
                hash.update(stamp);
            }
        }
        let bytes = hash.finalize();
        let bucket = bytes[0] % 8;
        let path = home
            .join(".cache/orch/statusline")
            .join(format!("{bucket}.json"));
        Self {
            path,
            tag: bytes.into(),
        }
    }
    fn hit(&self, repo: &mut Repository) -> Option<()> {
        let age = fs::metadata(&self.path)
            .ok()?
            .modified()
            .ok()?
            .elapsed()
            .ok()?;
        if age >= TTL {
            return None;
        }
        let text = publish::read(&self.path).ok()?;
        let (id, remote, upstream): ([u8; 32], String, String) =
            serde_json::from_str(&text).ok()?;
        if id != self.tag {
            return None;
        }
        repo.remote = remote;
        repo.upstream = upstream;
        Some(())
    }
    fn lock(&self) -> io::Result<fs::File> {
        let path = self.path.with_extension("lock");
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let file = fs::File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path)?;
        file.try_lock()?;
        Ok(file)
    }
    fn save(&self, repo: &Repository) {
        let url = web(&repo.remote).unwrap_or_default();
        if let Ok(data) = serde_json::to_string(&(&self.tag, url, &repo.upstream))
            && data.len() <= 8192
        {
            let _ = publish::write(&self.path, &data);
        }
    }
}
pub(super) fn resolve(
    home: &Path,
    config: &Path,
    repo: &mut Repository,
    lookup: impl FnOnce(&mut Repository),
) {
    let key = Key::new(home, config, &repo.branch);
    if key.hit(repo).is_some() {
        return;
    }
    let _lock = match key.lock() {
        Ok(lock) => lock,
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
        Err(_) => return lookup(repo),
    };
    if key.hit(repo).is_some() {
        return;
    }
    lookup(repo);
    if key.tag == Key::new(home, config, &repo.branch).tag {
        key.save(repo);
    }
}
#[test]
fn hits_invalidation_and_contention() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let file = root.join("config");
    let mut repo = Repository::default();
    let lookup = |r: &mut Repository| r.remote = "https://secret@github.com/test/repo.git".into();
    resolve(root, &file, &mut repo, lookup);
    let key = Key::new(root, &file, "");
    assert!(!publish::read(&key.path).unwrap().contains("secret"));
    repo.remote.clear();
    resolve(root, &file, &mut repo, |_| panic!("warm cache"));
    assert_eq!(repo.remote, "https://github.com/test/repo");
    fs::write(&file, "changed").unwrap();
    repo.remote.clear();
    let lock = Key::new(root, &file, "").lock().unwrap();
    resolve(root, &file, &mut repo, |_| panic!("busy"));
    assert_eq!(repo.remote, "");
    drop(lock);
    resolve(root, &file, &mut repo, lookup);
    assert!(repo.remote.contains("secret"));
    repo.branch = "topic".into();
    resolve(root, &file, &mut repo, |r| r.remote.clear());
    assert_eq!(repo.remote, "");
}
