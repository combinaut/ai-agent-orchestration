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
