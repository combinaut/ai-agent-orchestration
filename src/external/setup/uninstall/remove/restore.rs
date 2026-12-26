use super::{Error, Path, PathBuf, Plan, apply, fs};
use crate::external::setup::{herdr_binary, transaction::copy_tree, uninstall::originals::Legacy};
use std::{collections::BTreeSet, io, os::unix::fs::symlink};

impl Plan {
    pub(crate) fn has_legacy(&self) -> bool {
        self.record.legacy.is_some()
    }

    pub(crate) fn restore(&self) -> Result<(PathBuf, Vec<String>), Error> {
        let legacy = self
            .record
            .legacy
            .as_ref()
            .ok_or_else(|| Error::Refused("No previous kit was recorded.".into()))?;
        if self.root != self.home.join(".orch") {
            return Err(Error::Refused(
                "Cannot move a custom data directory.".into(),
            ));
        }
        legacy.check(self)?;
        let saved = tempfile::Builder::new()
            .prefix("orch-after-")
            .tempdir_in(&self.home)?;
        legacy.save_current(self, saved.path())?;
        let saved = saved.keep();
        let result = self.restore_files(legacy, &saved);
        result.map(|kept| (saved.clone(), kept)).map_err(|error| {
            Error::Probe(format!(
                "{error}. Current files saved in {}. Retry orch uninstall --restore-legacy.",
                saved.display()
            ))
        })
    }

    fn restore_files(&self, legacy: &Legacy, saved: &Path) -> Result<Vec<String>, Error> {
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
        fs::remove_file(saved.join("orch/setup/install.lock"))?;
        self.remove_binary(&mut kept)?;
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
        let clone = plan.home.join(".claude/ai-agent-orchestration");
        self.check_checkout(&clone)?;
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
            if path.is_symlink() || path.is_file() {
                let relative = path.strip_prefix(&plan.home).map_err(io::Error::other)?;
                copy_tree(path, &saved.join("files").join(relative), false)?;
            }
        }
        Ok(())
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
