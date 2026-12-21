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

    pub(super) fn save(&mut self, p: &Path) -> Result<(), Error> {
        let dest = self.free_path(p)?;
        let meta = fs::symlink_metadata(p)?;
        if meta.is_file() {
            self.modes.insert(p.into(), meta.permissions().mode());
        }
        fs::rename(p, dest)?;
        Ok(())
    }

    pub(super) fn retire(&mut self, p: &Path) -> Result<(), Error> {
        if p.is_symlink() && fs::read_link(p)?.starts_with(&self.facts.layout.repo) {
            fs::remove_file(p)?;
            return Ok(());
        }
        self.save(p)
    }
}
