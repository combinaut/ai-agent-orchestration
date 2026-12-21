use super::{Error, Path, PathBuf, Writer, fs, parent};
use std::os::unix::fs::PermissionsExt;

impl Writer<'_> {
    fn free_path(&self, p: &Path) -> Result<PathBuf, Error> {
        let layout = &self.facts.layout;
        let base = if let Ok(rel) = p.strip_prefix(layout.claude()) {
            self.backup.join(rel)
        } else if let Ok(rel) = p.strip_prefix(&layout.home) {
            self.backup.join("home").join(rel)
        } else {
            self.backup
                .join("root")
                .join(p.strip_prefix("/").unwrap_or(p))
        };
        if base
            .components()
            .any(|c| c == std::path::Component::ParentDir)
        {
            return Err(Error::Refused("invalid backup path".into()));
        }
        fs::create_dir_all(parent(&base)?)?;
        let mut dest = base.clone();
        for n in 1..=10000 {
            if !dest.try_exists()? && !dest.is_symlink() {
                return Ok(dest);
            }
            dest = PathBuf::from(format!("{}.{n}", base.display()));
        }
        Err(Error::Refused("backup directory full".into()))
    }

    pub(super) fn backup(&mut self, path: &Path, writing: bool) -> Result<(), Error> {
        let settings = path == self.facts.layout.claude().join("settings.json");
        let target = if settings && path.is_symlink() {
            path.canonicalize()?
        } else {
            path.to_owned()
        };
        if !target.is_file()
            || target.is_symlink()
            || !writing && !self.files.contains_key(path) && !settings
        {
            return self.save(path);
        }
        let dest = self.free_path(path)?;
        fs::copy(&target, &dest)?;
        self.modes
            .insert(target.clone(), target.metadata()?.permissions().mode());
        self.saved.push((path.into(), dest.clone()));
        self.copies.insert(target, dest);
        Ok(())
    }

    pub(super) fn save(&mut self, p: &Path) -> Result<(), Error> {
        let dest = self.free_path(p)?;
        let meta = fs::symlink_metadata(p)?;
        if meta.is_file() {
            self.modes.insert(p.into(), meta.permissions().mode());
        }
        self.log.append(p, Some(&dest), None, None)?;
        fs::rename(p, &dest)?;
        self.saved.push((p.into(), dest));
        Ok(())
    }
}
impl Writer<'_> {
    pub(super) fn convert(
        &mut self,
        p: &Path,
        change: &crate::domain::setup::config::Conversion,
    ) -> Result<(), Error> {
        if p.is_symlink() || super::read(p)? != change.original {
            return Err(Error::Refused(format!(
                "{} changed during install",
                p.display()
            )));
        }
        self.notice = Some(format!(
            "converted {}: {}. legacy.scan has no built-in rules",
            p.display(),
            change.changes.join(", ")
        ));
        self.replace(p, change.updated.as_bytes(), 0o600)
    }
}
pub(super) fn mode_for(path: &Path) -> u32 {
    if path.ends_with("pr-tabs-host") {
        0o755
    } else {
        0o644
    }
}
