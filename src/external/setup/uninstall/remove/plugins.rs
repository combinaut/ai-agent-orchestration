use super::{Plan, apply};
use crate::domain::setup::Herdr;
use crate::external::setup::{herdr_binary, machine};

fn list(
    bin: &std::path::Path,
    kept: &mut Vec<String>,
) -> Option<std::collections::BTreeMap<String, String>> {
    let reason = if !bin.is_file() {
        "Herdr was not found"
    } else if let Ok(plugins) = machine::plugins(bin, &Herdr::Current) {
        return Some(plugins);
    } else {
        "the plugin list was unavailable"
    };
    kept.push(format!("Herdr plugins because {reason}. Check `herdr plugin list` and unlink kit plugins with `herdr plugin unlink ID`."));
    None
}

impl Plan {
    pub(super) fn plugins(&self, kept: &mut Vec<String>) {
        if self.record.plugins.is_empty() {
            return;
        }
        let bin = herdr_binary(&self.home);
        let Some(current) = list(&bin, kept) else {
            return;
        };
        let mut failed = Vec::new();
        for (id, src) in &self.record.plugins {
            let Some(source) = current.get(id) else {
                continue;
            };
            if source != &format!("local:{}", src.display()) {
                kept.push(format!("plugin {id} because it points to another source."));
                continue;
            }
            if apply::run(&bin, &["plugin", "unlink", id]).is_err() {
                failed.push(id.as_str());
            }
        }
        if !failed.is_empty() {
            let ids = shlex::try_join(failed).unwrap_or_default();
            kept.push(format!("Herdr plugins. Start Herdr and run: for id in {ids}; do herdr plugin unlink \"$id\"; done"));
        }
    }
}
