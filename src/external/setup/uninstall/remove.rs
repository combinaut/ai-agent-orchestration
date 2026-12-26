use super::super::{paths, service_home, session::Lock};
use super::{Error, Path, PathBuf, Record, apply, digest, fs, path, required_home, shared};
use crate::domain::setup::HerdrHook;
mod plugins;

pub(crate) struct Plan {
    root: PathBuf,
    home: PathBuf,
    record: Record,
    _lock: Lock,
}

impl Plan {
    pub(crate) fn skips_services(&self) -> bool {
        !service_home::allows(&self.home)
    }

    pub(crate) fn load() -> Result<Option<Self>, Error> {
        let home = required_home()?;
        let root = paths::orch(&home)?;
        if !path(&root).try_exists()? {
            return Ok(None);
        }
        let lock = Lock::acquire(root.join("setup/install.lock"))?;
        let mut record = Record::load(&root)?;
        record.include_sidebar(&home)?;
        Ok(Some(Self {
            root,
            home,
            record,
            _lock: lock,
        }))
    }

    pub(crate) fn items(&self) -> Vec<String> {
        let r = &self.record;
        let mut items = vec![];
        if r.files.keys().any(|p| p.ends_with(".local/bin/orch")) {
            items.push("orch binary (~/.local/bin/orch)".into());
        }
        if !r.profiles.is_empty() {
            items.push("Claude hooks, permissions and status line".into());
        }
        if !r.codex_guards.is_empty() {
            items.push("Codex guard".into());
        }
        items.push(format!(
            "Skills, commands and data links ({} links)",
            r.links.len()
        ));
        for hook in HerdrHook::ALL {
            if !r.owned_hooks(hook).is_empty() {
                items.push(hook.label().into());
            }
        }
        items.extend(r.plugins.keys().map(|id| format!("Herdr plugin {id}")));
        items.extend(
            r.blocks
                .keys()
                .map(|p| format!("Managed settings in {}", p.display())),
        );
        items.extend(
            r.files
                .keys()
                .filter(|p| !p.ends_with("bin/orch"))
                .map(|p| p.display().to_string()),
        );
        items
    }

    pub(crate) fn remove(&self, delete: bool) -> Result<Vec<String>, Error> {
        if delete && self.root != self.home.join(".orch") {
            return Err(Error::Refused(
                "Only ~/.orch can be deleted. Keep the custom data directory.".into(),
            ));
        }
        let mut kept = vec![];
        let skip_services = self.skips_services();
        if !skip_services {
            self.services(&mut kept)?;
        }
        self.plugins(&mut kept);
        self.remove_integrations(&mut kept);
        self.record.remove_hooks(&mut kept)?;
        self.record.remove_blocks(&mut kept)?;
        let remaining = self.links(&mut kept)?;
        self.remove_files(skip_services, &mut kept)?;
        if remaining {
            kept.push("Installation record and data because some kit links remain. Restore their parent paths and rerun uninstall.".into());
            return Ok(kept);
        }
        if delete {
            fs::remove_dir_all(&self.root)?;
        } else {
            fs::remove_file(path(&self.root))?;
        }
        Ok(kept)
    }

    fn remove_integrations(&self, kept: &mut Vec<String>) {
        let hooks = HerdrHook::ALL.into_iter().flat_map(|hook| {
            self.record
                .owned_hooks(hook)
                .iter()
                .map(move |dir| (hook, dir))
        });
        for (hook, dir) in hooks {
            if let Err(reason) = super::super::herdr_hook::uninstall(&self.home, dir, hook) {
                kept.push(format!("{} because {reason}.", hook.label()));
            }
        }
    }

    fn remove_files(&self, skip_services: bool, kept: &mut Vec<String>) -> Result<(), Error> {
        for (p, hash) in &self.record.files {
            if skip_services && self.record.services.contains(p) {
                continue;
            }
            if shared::regular(p) && digest(p)? == *hash {
                remove_managed_file(p, kept)?;
            } else if p.is_symlink() || p.try_exists()? {
                kept.push(format!(
                    "{} because the file or its path changed.",
                    p.display()
                ));
            }
        }
        Ok(())
    }

    fn links(&self, kept: &mut Vec<String>) -> Result<bool, Error> {
        let mut remaining = false;
        for (p, target) in self.record.links.iter().rev() {
            if !p.is_symlink() && !p.try_exists()? {
                continue;
            }
            if !self.safe_parent(p) {
                remaining |= fs::read_link(p).ok().as_ref() == Some(target);
                kept.push(format!("{} because its parent path changed.", p.display()));
            } else if fs::read_link(p).ok().as_ref() != Some(target) {
                kept.push(format!("{} because the link was replaced.", p.display()));
            } else {
                fs::remove_file(p)?;
            }
        }
        Ok(remaining)
    }

    fn safe_parent(&self, p: &Path) -> bool {
        if parent_unchanged(p, &self.home) {
            return true;
        }
        let reports = self.home.join(".claude/worker-reports");
        p.parent() == Some(&reports)
            && parent_unchanged(&reports, &self.home)
            && fs::read_link(reports)
                .is_ok_and(|d| d == self.root.join("reports") && !d.is_symlink())
    }

    fn services(&self, kept: &mut Vec<String>) -> Result<(), Error> {
        for p in &self.record.services {
            if shared::regular(p) && self.record.files.get(p) == Some(&digest(p)?) {
                apply::services::unregister(&self.home, p)?;
            } else {
                kept.push(format!(
                    "service {} because its installed file is missing or changed.",
                    p.display()
                ));
            }
        }
        Ok(())
    }
}

fn parent_unchanged(p: &Path, home: &Path) -> bool {
    p.starts_with(home)
        && !p
            .ancestors()
            .skip(1)
            .take_while(|d| *d != home)
            .any(|dir| dir != home.join(".claude") && dir.is_symlink())
}

fn remove_managed_file(path: &Path, kept: &mut Vec<String>) -> Result<(), Error> {
    if path.ends_with(".local/bin/orch") {
        crate::external::update::remove_backups(path)?;
    }
    if !path.ends_with(".gemini/config/plugins/ai-agent-orchestration/hooks.json") {
        return Ok(fs::remove_file(path)?);
    }
    let Some(mut doc) = shared::read_hooks(path, kept)? else {
        return Ok(());
    };
    crate::domain::setup::prune_agy(&mut doc);
    if doc == serde_json::json!({}) {
        return Ok(fs::remove_file(path)?);
    }
    let text = serde_json::to_string_pretty(&doc).map_err(std::io::Error::other)?;
    shared::replace(path, &format!("{text}\n"))
}
