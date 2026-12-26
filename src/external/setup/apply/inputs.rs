use super::{Error, Path, Writer};

impl Writer<'_> {
    pub(super) fn write_document(
        &mut self,
        p: &Path,
        dest: &Path,
        body: &[u8],
        mode: u32,
    ) -> Result<(), Error> {
        let f = self.facts;
        let original = if p == f.settings.path {
            self.original
        } else if f.layout.hook_file(p) || p == f.layout.codex_rules() {
            f.content(p)
        } else if let Some(logical) = f.instruction(p) {
            f.content(&logical)
        } else {
            return self.replace(dest, body, mode);
        };
        let changed = || {
            Error::Refused(format!(
                "{} changed during setup. Kept your edit.",
                dest.display()
            ))
        };
        if dest.is_symlink() || dest.try_exists()? != original.is_some() {
            return Err(changed());
        }
        if let Some(before) = original {
            if !self.checked(dest, body, mode, Some(before))? {
                return Err(changed());
            }
            return Ok(());
        }
        let tmp = Self::stage(dest, body, |dir| tempfile::NamedTempFile::new_in(dir))?;
        self.commit(dest, body, mode, tmp)
    }
}
