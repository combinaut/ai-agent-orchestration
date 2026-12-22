use super::super::{herdr_binary, machine, paths, session::Lock};
use super::{Error, Herdr, Path, PathBuf, Record, apply, digest, fs, path, required_home, shared};

pub(crate) struct Plan {
    root: PathBuf,
    home: PathBuf,
    record: Record,
    _lock: Lock,
}

impl Plan {
    pub(crate) fn load() -> Result<Option<Self>, Error> {
        let home = required_home()?;
        let root = paths::orch(&home)?;
        if !path(&root).try_exists()? {
            return Ok(None);
        }
        let record = Record::load(&root)?;
        let lock = Lock::acquire(root.join("setup/install.lock"))?;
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
        if r.hooks.is_some() {
            items.push("Claude hooks, permissions and status line".into());
        }
        items.push(format!(
            "Skills, commands and data links ({} links)",
            r.links.len()
        ));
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

    pub(crate) fn remove(&self, delete: bool) -> Result<(), Error> {
        if delete && self.root != self.home.join(".orch") {
            return Err(Error::Refused(
                "Only ~/.orch can be deleted. Keep the custom data directory.".into(),
            ));
        }
        self.services()?;
        self.plugins()?;
        if let Some(hooks) = &self.record.hooks {
            hooks.remove()?;
        }
        for (p, blocks) in &self.record.blocks {
            remove_blocks(p, blocks)?;
        }
        for (p, target) in &self.record.links {
            if fs::read_link(p).ok().as_ref() == Some(target) && parent_unchanged(p, &self.home) {
                fs::remove_file(p)?;
            }
        }
        for (p, hash) in &self.record.files {
            if shared::regular(p) && digest(p)? == *hash {
                fs::remove_file(p)?;
            }
        }
        if delete {
            fs::remove_dir_all(&self.root)?;
        } else {
            fs::remove_file(path(&self.root))?;
        }
        Ok(())
    }

    fn services(&self) -> Result<(), Error> {
        for p in &self.record.services {
            if shared::regular(p) && self.record.files.get(p) == Some(&digest(p)?) {
                apply::services::unregister(p)?;
            }
        }
        Ok(())
    }

    fn plugins(&self) -> Result<(), Error> {
        if self.record.plugins.is_empty() {
            return Ok(());
        }
        let bin = herdr_binary(&self.home);
        if !bin.is_file() {
            return Ok(());
        }
        let current = machine::plugins(&bin, &Herdr::Current)?;
        for (id, src) in &self.record.plugins {
            if current.get(id) == Some(&format!("local:{}", src.display())) {
                apply::run(&bin, &["plugin", "unlink", id])?;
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
            .any(Path::is_symlink)
}

fn remove_blocks(p: &Path, blocks: &[String]) -> Result<(), Error> {
    if !shared::regular(p) {
        return Ok(());
    }
    let original = fs::read_to_string(p)?;
    let mut text = original.clone();
    for block in blocks {
        if text.matches(block).count() == 1 {
            text = text.replacen(block, "", 1);
        }
    }
    if text != original {
        shared::replace(p, &text)?;
    }
    Ok(())
}
