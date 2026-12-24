use super::super::git;
use super::{Error, Layout, Path, PathBuf, Transaction, apply, fs, io};
use tempfile::TempDir;
use walkdir::WalkDir;

#[derive(Debug)]
pub(super) enum Change {
    Published(apply::Published),
    Created(PathBuf),
    Restore(PathBuf, PathBuf),
    Move(PathBuf, PathBuf),
    Update(PathBuf, String, String, String),
    Snapshot(PathBuf, TempDir),
}

fn remove(p: &Path) -> io::Result<()> {
    if p.is_symlink() || p.is_file() {
        fs::remove_file(p)?;
    }
    Ok(())
}

impl Change {
    pub(super) fn revert(&self) -> Result<(), Error> {
        match self {
            Self::Update(p, branch, old, new) => restore(p, branch, old, new)?,
            Self::Published(write) => undo_write(write)?,
            Self::Created(p) => remove(p)?,
            Self::Restore(p, saved) | Self::Move(saved, p) => {
                if p.is_dir() && !p.is_symlink() {
                    fs::remove_dir(p)?;
                }
                if saved.is_dir() && p.is_symlink() {
                    fs::remove_file(p)?;
                }
                fs::rename(saved, p)?;
            }
            Self::Snapshot(p, tmp) => {
                remove(p)?;
                copy_tree(&tmp.path().join("original"), p)?;
            }
        }
        Ok(())
    }
}

impl Transaction {
    pub(in crate::external::setup) fn update(
        &mut self,
        repo: &Path,
        new: &str,
    ) -> Result<(), Error> {
        let branch = git(repo, &["symbolic-ref", "HEAD"])?;
        let old = git(repo, &["rev-parse", "HEAD"])?;
        git(
            repo,
            &["merge", "-q", "--ff-only", "--no-overwrite-ignore", new],
        )?;
        self.changes
            .push(Change::Update(repo.into(), branch, old, new.into()));
        Ok(())
    }
}

fn restore(repo: &Path, branch: &str, old: &str, new: &str) -> Result<(), Error> {
    if git(repo, &["symbolic-ref", "HEAD"])? != branch
        || !git(repo, &["status", "--porcelain"])?.is_empty()
    {
        return Err(Error::Refused("The checkout changed during setup.".into()));
    }
    git(repo, &["update-ref", branch.trim(), old.trim(), new])?;
    git(repo, &["read-tree", "-u", "-m", new, old.trim()])?;
    Ok(())
}

pub(in crate::external::setup) fn copy_tree(src: &Path, dest: &Path) -> Result<(), Error> {
    fs::create_dir_all(apply::parent(dest)?)?;
    for entry in WalkDir::new(src).follow_root_links(false) {
        let entry = entry.map_err(io::Error::other)?;
        let path = entry.path();
        let target = if path == src {
            dest.into()
        } else {
            dest.join(path.strip_prefix(src).map_err(io::Error::other)?)
        };
        if path.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(path)?, target)?;
        } else if path.is_dir() {
            fs::create_dir(&target)?;
            fs::set_permissions(target, path.metadata()?.permissions())?;
        } else if path.is_file() {
            fs::copy(path, target)?;
        } else {
            return Err(Error::Refused(format!("Cannot back up {}", path.display())));
        }
    }
    Ok(())
}

impl Transaction {
    pub(super) fn writes(&mut self, writer: &mut apply::Writer<'_>) {
        let published = writer.published.take();
        for (path, backup) in &writer.saved {
            if writer.copies.values().any(|p| p == backup)
                || published.as_ref().and_then(|w| w.backup.as_ref()) == Some(backup)
            {
                continue;
            }
            self.changes
                .push(Change::Restore(path.clone(), backup.clone()));
        }
        if let Some(write) = published {
            self.changes.push(Change::Published(write));
        }
    }
    pub(super) fn snapshot(&mut self, p: &Path) -> Result<(), Error> {
        let tmp = tempfile::tempdir()?;
        copy_tree(p, &tmp.path().join("original"))?;
        self.changes.push(Change::Snapshot(p.into(), tmp));
        Ok(())
    }
    pub(super) fn save_pair(&mut self, p: &Path, d: &Path) -> Result<(), Error> {
        self.snapshot(p)?;
        self.snapshot(d)
    }
    pub(super) fn pair_saved(&self, p: &Path) -> bool {
        self.changes
            .iter()
            .any(|c| matches!(c,Change::Snapshot(q,_) if q==p))
    }
    pub(super) fn copy_state(&mut self, l: &Layout, p: &Path) -> Result<(), Error> {
        self.missing(
            &l.claude()
                .join("coordinator/watchers/.migration-state-copied"),
        );
        for (src, dest) in [("bindings", "bindings"), ("prod-context", "watchers")] {
            let source = p.join(src);
            let target = l.orch.join("state").join(dest);
            self.imports(&source, &target)?;
        }
        Ok(())
    }
    fn imports(&mut self, src: &Path, dest: &Path) -> Result<(), Error> {
        if !src.exists() {
            return Ok(());
        }
        for entry in WalkDir::new(src) {
            let entry = entry.map_err(io::Error::other)?;
            if entry.file_type().is_file() {
                self.missing(&dest.join(entry.path().strip_prefix(src).map_err(io::Error::other)?));
            }
        }
        Ok(())
    }
}

fn undo_write(write: &apply::Published) -> Result<(), Error> {
    let path = &write.path;
    if path.is_symlink() || super::uninstall::digest(path).as_ref().ok() != Some(&write.hash) {
        return Err(Error::Refused(format!(
            "{} changed during setup. Kept your edit.",
            path.display()
        )));
    }
    if let Some(saved) = &write.backup {
        fs::rename(saved, path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}
