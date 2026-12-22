use super::{Error, Facts, Record, fs, relocate};
use crate::domain::setup::Entry;

impl Record {
    pub(super) fn adopt(&mut self, f: &Facts) -> Result<(), Error> {
        let l = &f.layout;
        let Some(manifest) = &f.manifest else {
            return Ok(());
        };
        if relocate::complete(&l.orch)? {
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
