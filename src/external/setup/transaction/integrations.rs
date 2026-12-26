use super::{Error, Facts, Layout, Transaction, apply};
use crate::domain::setup::HerdrHook;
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
    pub(super) fn revert_integrations(&self, f: &Facts) -> (Vec<String>, Vec<&str>) {
        let mut errors = vec![];
        let mut kept = vec![];
        let bin = super::super::herdr_binary(&f.layout.home);
        for id in self
            .plugins
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
        {
            match restore_plugin(&bin, id, f) {
                Ok(true) => (),
                Ok(false) => kept.push(id.as_str()),
                Err(e) => errors.push(e.to_string()),
            }
        }
        for p in &self.services {
            if let Err(e) = manage(f, p, Mode::Stop) {
                errors.push(e.to_string());
            }
        }
        (errors, kept)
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

fn restore_plugin(bin: &std::path::Path, id: &str, f: &Facts) -> Result<bool, Error> {
    let plugins = super::super::machine::plugins(bin, &crate::domain::setup::Herdr::Current)?;
    let old = f.integration.plugins.get(id);
    if plugins.get(id) == old {
        return Ok(true);
    }
    if plugins.contains_key(id) && !apply::unlink::plugin(bin, id)? {
        return Ok(false);
    }
    if let Some(source) = old {
        let path = source
            .strip_prefix("local:")
            .ok_or_else(|| Error::Probe(format!("Restore {id} from {source}")))?;
        apply::run(bin, &["plugin", "link", path])?;
    }
    Ok(true)
}

impl Transaction {
    pub(in crate::external::setup) fn install_herdr_hook(
        &mut self,
        facts: &Facts,
        record: &mut Option<super::uninstall::Record>,
        hook: HerdrHook,
    ) -> Result<(), Error> {
        use super::super::herdr_hook;
        let record = record
            .as_mut()
            .ok_or_else(|| Error::Probe("Missing install record".into()))?;
        let target = herdr_hook::target(&facts.layout, hook)?;
        let mut undo = Self::default();
        for file in &target.files {
            undo.preserve(file)?;
        }
        let result = herdr_hook::install(&facts.layout.home, &target.dir, hook)
            .and_then(|()| record.claim(facts, hook, &target.dir, target.own));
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
