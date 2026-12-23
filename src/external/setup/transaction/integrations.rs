use super::{Error, Facts, Layout, Transaction, apply};
use apply::services::{Mode, manage};

impl Transaction {
    pub(super) fn herdr_config(&mut self, l: &Layout) -> Result<(), Error> {
        let p = super::super::apply::keys::path(&l.home);
        if p.is_file() {
            self.record.prior_keys = std::fs::read_to_string(&p)?;
            self.snapshot(&p.canonicalize()?)?;
        } else {
            self.missing(&p);
        }
        Ok(())
    }
    pub(super) fn revert_integrations(&self, f: &Facts) -> Vec<String> {
        let mut errors = vec![];
        let bin = super::super::herdr_binary(&f.layout.home);
        for id in self
            .plugins
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
        {
            if let Err(e) = restore_plugin(&bin, id, f) {
                errors.push(e.to_string());
            }
        }
        for p in &self.services {
            if let Err(e) = manage(f, p, Mode::Stop) {
                errors.push(e.to_string());
            }
        }
        errors
    }
    pub(super) fn resume_services(&self, f: &Facts, errors: &mut Vec<String>) {
        for (p, active) in &f.units.services {
            if *active
                && (self.services.contains(p) || f.switching)
                && let Err(e) = manage(f, p, Mode::Register)
            {
                errors.push(e.to_string());
            }
        }
    }
}

fn restore_plugin(bin: &std::path::Path, id: &str, f: &Facts) -> Result<(), Error> {
    let plugins = super::super::machine::plugins(bin, &crate::domain::setup::Herdr::Current)?;
    let old = f.integration.plugins.get(id);
    if plugins.get(id) == old {
        return Ok(());
    }
    if plugins.contains_key(id) {
        apply::run(bin, &["plugin", "unlink", id])?;
    }
    if let Some(source) = old {
        let path = source
            .strip_prefix("local:")
            .ok_or_else(|| Error::Probe(format!("Restore {id} from {source}")))?;
        apply::run(bin, &["plugin", "link", path])?;
    }
    Ok(())
}

impl Transaction {
    pub(in crate::external::setup) fn install_herdr_claude(
        &mut self,
        facts: &Facts,
        record: &mut Option<super::uninstall::Record>,
    ) -> Result<(), Error> {
        use super::super::herdr_claude;
        let record = record
            .as_mut()
            .ok_or_else(|| Error::Probe("Missing install record".into()))?;
        let (dir, hook, settings, own) = herdr_claude::target(&facts.layout)?;
        let mut undo = Self::default();
        undo.preserve(&hook)?;
        undo.preserve(&settings)?;
        let result = herdr_claude::install(&facts.layout.home, &dir).and_then(|()| {
            if !own || !record.herdr_claude.insert(dir.clone()) {
                return Ok(());
            }
            let result = record.save(facts);
            if result.is_err() {
                record.herdr_claude.remove(&dir);
            }
            result
        });
        if let Err(error) = result {
            let mut errors = vec![];
            undo.restore_files(&mut errors);
            if !errors.is_empty() {
                return Err(Error::Probe(format!(
                    "{error}. Incomplete rollback: {}",
                    errors.join(", ")
                )));
            }
            undo.remove_dirs()?;
            return Err(error);
        }
        self.changes.extend(undo.changes);
        self.dirs.extend(undo.dirs);
        Ok(())
    }
}
