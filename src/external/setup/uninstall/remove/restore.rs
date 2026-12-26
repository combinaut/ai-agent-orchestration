use super::{Error, Path, PathBuf, Plan, apply, fs};
use crate::external::setup::{herdr_binary, transaction::copy_tree, uninstall::originals::Legacy};
use std::{collections::BTreeSet, io, os::unix::fs::symlink};

impl Plan {
    pub(crate) fn has_legacy(&self) -> bool {
        self.record.legacy.is_some()
    }

    pub(crate) fn restore(mut self) -> Result<(PathBuf, Vec<String>), Error> {
        if self.root != self.home.join(".orch") {
            return Err(Error::Refused(
                "Cannot move a custom data directory.".into(),
            ));
        }
        self.legacy()?.check(&self)?;
        let saved = self.archive()?;
        let result = self.restore_files(&saved);
        result.map(|kept| (saved.clone(), kept)).map_err(|error| {
            Error::Probe(format!(
                "{error}. Archive at {}. Retry orch uninstall --restore-legacy.",
                saved.display()
            ))
        })
    }

    fn legacy(&self) -> Result<&Legacy, Error> {
        self.record
            .legacy
            .as_ref()
            .ok_or_else(|| Error::Refused("No previous kit was recorded.".into()))
    }

    fn restore_files(&self, saved: &Path) -> Result<Vec<String>, Error> {
        let legacy = self.legacy()?;
        let files = saved.join("files");
        if files.is_dir() {
            legacy.save_current(self, &files)?;
        } else {
            let pending = saved.join("pending");
            legacy.save_current(self, &pending)?;
            fs::rename(pending, files)?;
        }
        let mut kept = Vec::new();
        if self.clean(&mut kept, true)? {
            return Err(Error::Refused(kept.join(" ")));
        }
        for (path, source) in &legacy.originals {
            if !path.is_symlink() && path.is_dir() && source.is_dir() {
                continue;
            }
            publish(path, |stage| copy_tree(source, stage, false))?;
        }
        for (path, target) in &legacy.links {
            publish(path, |stage| Ok(symlink(target, stage)?))?;
        }
        legacy.activate(&self.home)?;
        fs::rename(&self.root, saved.join("orch"))?;
        self.remove_binary(&mut kept)?;
        fs::remove_file(saved.join("orch/setup/install.lock"))?;
        Ok(kept)
    }
}

fn publish(path: &Path, write: impl FnOnce(&Path) -> Result<(), Error>) -> Result<(), Error> {
    let parent = apply::parent(path)?;
    fs::create_dir_all(parent)?;
    let tmp = tempfile::tempdir_in(parent)?;
    let stage = tmp.path().join("original");
    write(&stage)?;
    fs::rename(stage, path).map_err(|e| Error::Read(path.into(), e))
}

impl Legacy {
    fn check(&self, plan: &Plan) -> Result<(), Error> {
        let default = plan.home.join(".claude/ai-agent-orchestration");
        self.check_checkout(self.checkout.as_deref().unwrap_or(&default))?;
        if let Some((path, backup)) = self.outside(&plan.home) {
            return Err(Error::Refused(format!(
                "{} is outside HOME. Save your edits. Run orch uninstall --yes, then run ./install.sh --stage=link in the old checkout. The original is at {}. Keep ~/.orch for the other backups.",
                path.display(),
                backup.display()
            )));
        }
        for source in self.originals.values() {
            if !source.starts_with(plan.root.join("setup/backups"))
                || source.is_symlink()
                || !source.try_exists()?
            {
                return Err(Error::Refused(format!(
                    "Check the backup at {}.",
                    source.display()
                )));
            }
        }
        for path in self.originals.keys().chain(self.links.keys()) {
            if !plan.safe_parent(path) || path.starts_with(&plan.root) {
                return Err(Error::Refused(format!(
                    "Check the original path at {}.",
                    path.display()
                )));
            }
        }
        Ok(())
    }

    fn save_current(&self, plan: &Plan, saved: &Path) -> Result<(), Error> {
        let retry = saved.is_dir();
        fs::create_dir_all(saved)?;
        let record = &plan.record;
        let files: BTreeSet<_> = self
            .originals
            .keys()
            .chain(self.links.keys())
            .chain(record.blocks.keys())
            .chain(record.codex_guards.keys())
            .chain(record.profiles.keys())
            .collect();
        for path in files {
            if path.is_symlink() && fs::read_link(path)?.starts_with(&plan.root) {
                continue;
            }
            if !path.is_symlink() && !path.is_file() {
                continue;
            }
            let relative = path.strip_prefix(&plan.home).map_err(io::Error::other)?;
            let dest = saved.join(relative);
            if !super::parent_unchanged(&dest, saved) {
                return Err(Error::Refused(format!(
                    "Check the archive at {}.",
                    dest.display()
                )));
            }
            if retry && self.already_saved(path, &dest)? {
                continue;
            }
            publish(&apply::available_path(&dest)?, |stage| {
                copy_tree(path, stage, false)
            })?;
        }
        Ok(())
    }

    fn already_saved(&self, path: &Path, dest: &Path) -> Result<bool, Error> {
        if path.is_symlink() {
            let target = fs::read_link(path)?;
            return Ok(self.links.get(path) == Some(&target)
                || dest.is_symlink() && fs::read_link(dest)? == target);
        }
        for other in self
            .originals
            .get(path)
            .into_iter()
            .map(PathBuf::as_path)
            .chain([dest])
        {
            if !other.is_symlink()
                && other.is_file()
                && super::digest(path)? == super::digest(other)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn activate(&self, home: &Path) -> Result<(), Error> {
        let bin = herdr_binary(home);
        for plugin in self.plugins.values() {
            apply::run(&bin, &["plugin", "link", &plugin.to_string_lossy()]).map_err(|_| {
                Error::Probe(format!("Could not link the Herdr plugin at {}. Start Herdr and run the same command again to continue", plugin.display()))
            })?;
        }
        for service in &self.running {
            apply::services::installed(home, service, apply::services::Mode::Register)?;
        }
        Ok(())
    }
}
