use super::super::machine;
use super::{Error, Facts, Path, Record, digest, fs, relocate};
use crate::domain::setup::Entry;

impl Record {
    pub(super) fn adopt(&mut self, f: &Facts) -> Result<(), Error> {
        let l = &f.layout;
        let Some(manifest) = &f.manifest else {
            return Ok(());
        };
        if relocate::complete(&l.orch)? || super::path(&l.orch).try_exists()? {
            return Ok(());
        }
        for path in manifest {
            if let Some(Entry::Link { target, .. }) = f.entries.get(path) {
                self.links.insert(path.clone(), target.clone());
            }
        }
        self.prior_keys.clear();
        for (id, source) in &f.integration.plugins {
            let Some(name) = id.strip_prefix("combinaut.") else {
                continue;
            };
            let path = l.repo.join(format!("env/herdr/{name}-plugin"));
            if *source == format!("local:{}", path.display()) {
                self.plugins.insert(id.clone(), path);
            }
        }
        self.adopt_files(f)?;
        self.adopt_documents(f)
    }

    fn adopt_documents(&mut self, f: &Facts) -> Result<(), Error> {
        let l = &f.layout;
        for path in [l.claude().join("CLAUDE.md"), l.codex.join("AGENTS.md")] {
            if let Some(text) = f.content(&path)
                && path.is_file()
            {
                self.sections(path.canonicalize()?, text);
            }
        }
        let settings = l.claude().join("settings.json");
        if let Some(text) = f.content(&settings)
            && fs::metadata(&settings)?.is_file()
            && let Ok(doc) = serde_json::from_str(text)
        {
            self.adopt_permissions(&settings, &doc)?;
        }
        Ok(())
    }
}

impl Record {
    fn adopt_file(&mut self, path: &Path) -> Result<(), Error> {
        if path.is_file() && !path.is_symlink() {
            let file = path.canonicalize()?;
            if let std::collections::btree_map::Entry::Vacant(entry) = self.files.entry(file) {
                entry.insert(digest(path)?);
            }
        }
        Ok(())
    }

    fn adopt_files(&mut self, f: &Facts) -> Result<(), Error> {
        let claude = f.layout.claude();
        self.adopt_file(&machine::font_path(&f.layout))?;
        let agy = f.layout.plugin().join("hooks.json");
        if f.content(&agy)
            .is_some_and(|s| s.contains("\"ai-agent-orchestration-guard-bash\""))
        {
            self.adopt_file(&agy)?;
        }
        self.adopt_file(&claude.join("coordinator/watchers/.registered-revision"))?;
        for (_, path) in &f.inventory.sources {
            if path.starts_with("coordinator")
                && path.extension().is_some_and(|ext| ext == "template")
            {
                self.adopt_file(&claude.join(path).with_extension(""))?;
            }
        }
        for path in f.units.services.keys() {
            self.adopt_file(path)?;
            if path.is_file() && self.files.contains_key(&path.canonicalize()?) {
                self.services.insert(path.canonicalize()?);
            }
        }
        Ok(())
    }
}
