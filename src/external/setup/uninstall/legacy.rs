use super::super::machine;
use super::{Error, Facts, Path, Record, digest, fs, relocate};
use crate::domain::setup::Entry;
use std::{collections::BTreeSet, path::PathBuf};

impl Record {
    pub(super) fn adopt(&mut self, f: &Facts, backup: &Path) -> Result<(), Error> {
        let l = &f.layout;
        let Some(manifest) = &f.manifest else {
            return Ok(());
        };
        if relocate::complete(&l.orch)? || super::path(&l.orch).try_exists()? {
            return Ok(());
        }
        let legacy = l.claude().join("ai-agent-orchestration");
        let linked = self.adopt_links(f, manifest, &legacy);
        self.adopt_file(&l.claude().join(".orch-links"))?;
        self.prior_keys.clear();
        self.adopt_plugins(f);
        self.adopt_files(f)?;
        self.adopt_documents(f)?;
        if linked && legacy.join("hooks/guard-bash.py").is_file() {
            self.legacy = Some(super::originals::Legacy::capture(self, f, backup)?);
        }
        Ok(())
    }

    fn adopt_links(&mut self, f: &Facts, manifest: &BTreeSet<PathBuf>, legacy: &Path) -> bool {
        let l = &f.layout;
        let targets = crate::domain::setup::targets(l, &f.inventory);

        let real = legacy.canonicalize().ok();
        let in_clone = |p: &Path| {
            p.starts_with(legacy) || real.as_ref().is_some_and(|root| p.starts_with(root))
        };
        for path in manifest {
            if let Some(Entry::Link { target, .. }) = f.entries.get(path)
                && (targets.get(path) == Some(target)
                    || in_clone(target)
                        && !target
                            .components()
                            .any(|c| c == std::path::Component::ParentDir)
                    || path.strip_prefix(l.claude()).is_ok_and(|rel| {
                        legacy.join(rel) == *target || l.repo.join(rel) == *target
                    }))
            {
                self.links.insert(path.clone(), target.clone());
            }
        }
        self.links.values().any(|p| in_clone(p))
    }

    fn adopt_plugins(&mut self, f: &Facts) {
        for name in crate::domain::setup::PLUGINS {
            let id = format!("combinaut.{name}");
            let Some(source) = f
                .integration
                .plugins
                .get(&id)
                .and_then(|s| s.strip_prefix("local:"))
            else {
                continue;
            };
            let path = Path::new(source);
            let Some(root) = path.ancestors().nth(3) else {
                continue;
            };
            if root.join(format!("env/herdr/{name}-plugin")) != path {
                continue;
            }
            if root == f.layout.repo || self.links.values().any(|p| p.starts_with(root)) {
                self.plugins.insert(id, path.to_owned());
            }
        }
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
        let settings = l.claude_settings();
        if let Some(text) = f.content(&settings)
            && fs::metadata(&settings)?.is_file()
            && let Ok(doc) = serde_json::from_str(text)
        {
            self.adopt_hooks(&settings, &doc)?;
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
        self.adopt_font(f)?;
        for rule in f.installed_agy_rules() {
            self.adopt_file(&rule)?;
        }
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

impl Record {
    fn adopt_font(&mut self, f: &Facts) -> Result<(), Error> {
        let font = machine::font_path(&f.layout);
        if font.is_file()
            && !font.is_symlink()
            && fs::read(&font)?
                == include_bytes!(
                    "../../../../env/herdr/agents-plugin/font/HerdrSidebarIcons-Regular.ttf"
                )
        {
            self.adopt_file(&font)?;
        }
        Ok(())
    }
}
