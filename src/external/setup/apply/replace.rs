use super::{Error, Path, PermissionsExt, Write, Writer, fs, parent};

impl Writer<'_> {
    pub(super) fn replace(
        &mut self,
        path: &Path,
        bytes: &[u8],
        default_mode: u32,
    ) -> Result<(), Error> {
        self.checked(path, bytes, default_mode, None).map(drop)
    }
    pub(super) fn checked(
        &mut self,
        path: &Path,
        bytes: &[u8],
        default_mode: u32,
        expected: Option<&str>,
    ) -> Result<bool, Error> {
        let tmp = Self::stage(path, bytes, |dir| tempfile::NamedTempFile::new_in(dir))?;
        if expected.is_some() && (path.is_symlink() || (path.try_exists()? && !path.is_file())) {
            return Err(Error::Refused("config is no longer a regular file".into()));
        }
        if !self.copies.contains_key(path) && (path.try_exists()? || path.is_symlink()) {
            self.backup(path, true)?;
        }
        let mode = if path.ends_with("pr-tabs-host") {
            default_mode
        } else {
            self.modes.get(path).copied().unwrap_or(default_mode)
        };
        if let Some(before) = expected
            && !self.unchanged(path, before)?
        {
            self.copies.remove(path);
            return Ok(false);
        }
        self.commit(path, bytes, mode, tmp)?;
        Ok(true)
    }
    pub(super) fn commit(
        &mut self,
        path: &Path,
        bytes: &[u8],
        mode: u32,
        tmp: tempfile::NamedTempFile,
    ) -> Result<(), Error> {
        use sha2::{Digest, Sha256};
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(mode & 0o777))?;
        if let Some(record) = &mut self.record {
            record.writing(self.facts, path, bytes, self.copies.contains_key(path))?;
        }
        let backup = self.copies.get(path).cloned();
        self.publish(path, tmp)?;
        self.published = Some(super::Published {
            path: path.into(),
            backup,
            hash: hex::encode(Sha256::digest(bytes)),
        });
        Ok(())
    }
    pub(super) fn stage(
        path: &Path,
        bytes: &[u8],
        create: impl FnOnce(&Path) -> std::io::Result<tempfile::NamedTempFile>,
    ) -> Result<tempfile::NamedTempFile, Error> {
        let dir = parent(path)?;
        fs::create_dir_all(dir)?;
        let mut tmp = create(dir)?;
        tmp.write_all(bytes)?;
        Ok(tmp)
    }
    fn publish(&mut self, path: &Path, tmp: tempfile::NamedTempFile) -> Result<(), Error> {
        if let Some(saved) = self.copies.remove(path) {
            if path.is_symlink() || fs::read(&saved)? != fs::read(path)? {
                return Err(Error::Refused(format!(
                    "{} changed during install",
                    path.display()
                )));
            }
            tmp.persist(path).map_err(|e| e.error)?;
        } else {
            tmp.persist_noclobber(path).map_err(|e| e.error)?;
        }
        Ok(())
    }
}
impl Writer<'_> {
    fn unchanged(&self, path: &Path, before: &str) -> Result<bool, Error> {
        match self.copies.get(path) {
            Some(saved) => {
                Ok(fs::read_to_string(saved)? == before && fs::read_to_string(path)? == before)
            }
            None => Ok(before.is_empty() && !path.try_exists()?),
        }
    }
}

impl Writer<'_> {
    pub(super) fn personal(&mut self, path: &Path, original: Option<&str>) -> Result<(), Error> {
        let body = self
            .files
            .remove(path)
            .ok_or_else(|| Error::Probe(format!("no content for {}", path.display())))?;
        let changed = || Error::Refused(format!("{} changed during migration", path.display()));
        if let Some(old) = original {
            if self.checked(path, body.as_bytes(), 0o600, Some(old))? {
                return Ok(());
            }
            return Err(changed());
        }
        let tmp = Self::stage(path, body.as_bytes(), |dir| {
            tempfile::NamedTempFile::new_in(dir)
        })?;
        if path.try_exists()? || path.is_symlink() {
            return Err(changed());
        }

        self.commit(path, body.as_bytes(), 0o600, tmp)
    }
}
