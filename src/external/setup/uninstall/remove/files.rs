use super::{Error, Path, digest, fs, shared};
pub(super) fn remove_managed_file(
    path: &Path,
    hash: &str,
    kept: &mut Vec<String>,
) -> Result<(), Error> {
    if !shared::regular(path) || digest(path)? != hash {
        if path.is_symlink() || path.try_exists()? {
            kept.push(format!(
                "{} because the file or its path changed.",
                path.display()
            ));
        }
        return Ok(());
    }
    if path.ends_with(".local/bin/orch") {
        for backup in crate::external::update::remove_backups(path)? {
            kept.push(format!("{}.", backup.display()));
        }
    }
    if !path.ends_with(".gemini/config/plugins/ai-agent-orchestration/hooks.json") {
        return Ok(fs::remove_file(path)?);
    }
    let Some(mut doc) = shared::read_hooks(path, kept)? else {
        return Ok(());
    };
    crate::domain::setup::prune_agy(&mut doc, &super::service_home::executable()?);
    if doc == serde_json::json!({}) {
        return Ok(fs::remove_file(path)?);
    }
    let text = serde_json::to_string_pretty(&doc).map_err(std::io::Error::other)?;
    shared::replace(path, &format!("{text}\n"))
}

impl super::Plan {
    pub(super) fn remove_files(
        &self,
        skip_services: bool,
        kept: &mut Vec<String>,
        restoring: bool,
    ) -> Result<(), Error> {
        for (p, hash) in &self.record.files {
            if skip_services && self.record.services.contains(p) {
                continue;
            }
            if !p.ends_with(".local/bin/orch") && !self.record.restores(p, restoring) {
                remove_managed_file(p, hash, kept)?;
            }
        }
        Ok(())
    }

    pub(super) fn remove_binary(&self, kept: &mut Vec<String>) -> Result<(), Error> {
        for (p, hash) in &self.record.files {
            if p.ends_with(".local/bin/orch") {
                remove_managed_file(p, hash, kept)?;
            }
        }
        Ok(())
    }

    pub(super) fn save_releases(&self) -> Result<(), Error> {
        let dir = self.root.canonicalize()?.join("releases");
        if dir.is_symlink() {
            return Ok(());
        }
        for repo in &self.record.releases {
            if repo.parent() != Some(&dir) || repo.is_symlink() || !repo.join(".git").is_dir() {
                continue;
            }
            let saved = tempfile::Builder::new()
                .prefix("checkout-")
                .tempdir_in(self.root.join("setup"))?;
            fs::rename(repo, saved.path().join("repo"))?;
            let _ = saved.keep();
        }
        Ok(())
    }
}
