use super::{
    Duration, Path, Repository,
    inputs::{self, Inputs},
    publish,
};
use crate::domain::statusline::web;
use crate::external::files::FileLock;
use sha2::{Digest, Sha256};
use std::{env, fs, io, path::PathBuf, time::SystemTime};

const TTL: Duration = Duration::from_secs(30);
pub(super) struct Key {
    path: PathBuf,
    tag: [u8; 32],
    defaults: Option<Inputs>,
}

impl Key {
    pub(super) fn new(home: &Path, config: &Path, dir: &Path, branch: &str) -> Self {
        let mut hash = Sha256::new();
        hash.update(dir.as_os_str().as_encoded_bytes());
        hash.update([0]);
        hash.update(branch.as_bytes());
        hash.update([0]);
        hash.update(env::var_os("PATH").unwrap_or_default().as_encoded_bytes());
        let bytes = hash.finalize();
        let bucket = bytes[0] % 8;
        let path = home
            .join(".claude/statusline")
            .join(format!("{bucket}.json"));
        let mut paths = std::collections::BTreeSet::from(inputs::defaults(home));
        paths.insert(config.to_owned());
        paths.insert(config.with_file_name("remotes"));
        paths.insert(config.with_file_name("branches"));
        paths.insert(dir.join("config.worktree"));
        let custom = env::vars_os().any(|(k, _)| k.as_encoded_bytes().starts_with(b"GIT_CONFIG"));
        let defaults = (!custom).then(|| Inputs::capture(paths)).flatten();
        Self {
            path,
            tag: bytes.into(),
            defaults,
        }
    }

    fn hit(&self, repo: &mut Repository) -> Option<()> {
        self.hit_at(repo, SystemTime::now)
    }

    fn hit_at(&self, repo: &mut Repository, now: impl FnOnce() -> SystemTime) -> Option<()> {
        let meta = fs::metadata(&self.path).ok()?;
        if meta.len() > 8192 || now().duration_since(meta.modified().ok()?).ok()? >= TTL {
            return None;
        }
        let text = publish::read(&self.path).ok()?;
        let (id, defaults, inputs, remote, upstream): ([u8; 32], Inputs, Inputs, String, String) =
            serde_json::from_str(&text).ok()?;
        if id != self.tag || &defaults != self.defaults.as_ref()? || !inputs.valid() {
            return None;
        }
        repo.remote = remote;
        repo.upstream = upstream;
        Some(())
    }
    fn lock(&self) -> io::Result<FileLock> {
        let path = self.path.with_extension("lock");
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let file = fs::File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path)?;
        Ok(FileLock::try_acquire(file)?)
    }
    fn save(&self, repo: &Repository, files: &Inputs) {
        let Some(defaults) = &self.defaults else {
            return;
        };
        let url = web(&repo.remote).unwrap_or_default();
        if defaults.valid()
            && files.valid()
            && let Ok(data) =
                serde_json::to_string(&(&self.tag, defaults, files, url, &repo.upstream))
            && data.len() <= 8192
        {
            let _ = publish::write(&self.path, &data);
        }
    }

    pub(super) fn resolve(
        &self,
        repo: &mut Repository,
        lookup: impl FnOnce(&mut Repository) -> Option<Inputs>,
    ) {
        if self.hit(repo).is_some() {
            return;
        }
        let _lock = match self.lock() {
            Ok(lock) => lock,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
            Err(_) => {
                lookup(repo);
                return;
            }
        };
        if self.hit(repo).is_none()
            && let Some(files) = lookup(repo)
        {
            self.save(repo, &files);
        }
    }
}

#[cfg(test)]
mod tests;
