use super::{Plan, apply};
use crate::domain::setup::Herdr;
use crate::external::setup::{herdr_binary, machine};

fn list(
    bin: &std::path::Path,
    kept: &mut Vec<String>,
    restoring: bool,
) -> Option<std::collections::BTreeMap<String, String>> {
    let reason = if !bin.is_file() {
        "Herdr was not found"
    } else if let Ok(plugins) = machine::plugins(bin, &Herdr::Current) {
        return Some(plugins);
    } else {
        "the plugin list was unavailable"
    };
    let hint = if restoring {
        ""
    } else {
        " and unlink kit plugins with `herdr plugin unlink ID`"
    };
    kept.push(format!(
        "Herdr plugins because {reason}. Check `herdr plugin list`{hint}."
    ));
    None
}

impl Plan {
    pub(super) fn plugins(&self, kept: &mut Vec<String>, restoring: bool) {
        if self.record.plugins.is_empty() {
            return;
        }
        let bin = herdr_binary(&self.home);
        let Some(current) = list(&bin, kept, restoring) else {
            return;
        };
        let mut failed = Vec::new();
        for (id, src) in &self.record.plugins {
            let relink = restoring
                && self
                    .record
                    .legacy
                    .as_ref()
                    .is_some_and(|old| old.plugins.contains_key(id));
            let Some(source) = current.get(id) else {
                continue;
            };
            if source != &format!("local:{}", src.display()) {
                kept.push(format!("plugin {id} because it points to another source."));
                continue;
            }
            if !matches!(apply::unlink::plugin(&bin, id), Ok(true)) && !relink {
                failed.push(id.as_str());
            }
        }
        if !failed.is_empty() {
            kept.push(apply::unlink::instruction(&failed));
        }
    }
}
