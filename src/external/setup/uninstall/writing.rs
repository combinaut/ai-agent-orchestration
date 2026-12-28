use super::{Digest, Error, Facts, Path, Record, Sha256, apply, io};

impl Record {
    pub(in crate::external::setup) fn writing(
        &mut self,
        f: &Facts,
        path: &Path,
        bytes: &[u8],
        backup: Option<&std::path::PathBuf>,
    ) -> Result<(), Error> {
        let existing = backup.is_some();
        let l = &f.layout;
        if personal(f, path) {
            return Ok(());
        }
        let file = apply::parent(path)?.canonicalize()?.join(
            path.file_name()
                .ok_or_else(|| Error::Refused("Missing filename".into()))?,
        );
        let matches =
            |p: &Path| path == p || p.is_symlink() && p.canonicalize().is_ok_and(|q| q == file);
        if matches(&l.claude_settings()) {
            self.hooks(f, file, bytes, backup)?;
        } else if matches(&l.codex.join("hooks.json")) {
            self.codex_guards.entry(file).or_insert(!existing);
        } else if managed_block(f, path) {
            if !existing {
                self.created_blocks.insert(file.clone());
            }
            self.sections(file, std::str::from_utf8(bytes).map_err(io::Error::other)?);
        } else {
            self.replacing = self
                .files
                .insert(file.clone(), hex::encode(Sha256::digest(bytes)))
                .map(|hash| (file, hash));
        }
        self.save(f)?;
        self.replacing = None;
        self.prior_hooks = None;
        Ok(())
    }
}

fn personal(f: &Facts, path: &Path) -> bool {
    let l = &f.layout;
    path.starts_with(&l.orch)
        || path == f.settings.path
        || f.settings.path.canonicalize().is_ok_and(|p| p == path)
        || path == l.home.join(".local/bin/herdr")
        || f.settings.conversions.contains_key(path)
        || f.settings.originals.contains_key(path)
}

fn managed_block(f: &Facts, path: &Path) -> bool {
    let l = &f.layout;
    path == apply::keys::path(&l.home)
        || path == l.codex_rules()
        || f.instruction(path).is_some()
        || f.integration.keys.as_ref().is_some_and(|(p, _)| p == path)
        || !path.starts_with(l.plugin()) && path.extension().is_some_and(|e| e == "md")
}
