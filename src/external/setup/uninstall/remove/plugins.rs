use super::{Error, Plan, apply};
use crate::domain::setup::Herdr;
use crate::external::setup::{herdr_binary, machine};

impl Plan {
    pub(super) fn plugins(&self, kept: &mut Vec<String>) {
        if self.record.plugins.is_empty() {
            return;
        }
        let bin = herdr_binary(&self.home);
        let listing = if bin.is_file() {
            machine::plugins(&bin, &Herdr::Current)
        } else {
            Err(Error::Probe("Herdr was not found".into()))
        };
        let current = match listing {
            Ok(plugins) => plugins,
            Err(error) => {
                kept.extend(
                    self.record
                        .plugins
                        .keys()
                        .map(|id| format!("plugin {id} because {error}.")),
                );
                return;
            }
        };
        for (id, src) in &self.record.plugins {
            let Some(source) = current.get(id) else {
                continue;
            };
            if source != &format!("local:{}", src.display()) {
                kept.push(format!("plugin {id} because it points to another source."));
                continue;
            }
            if let Err(error) = apply::run(&bin, &["plugin", "unlink", id]) {
                kept.push(format!("plugin {id} because {error}."));
            }
        }
    }
}
