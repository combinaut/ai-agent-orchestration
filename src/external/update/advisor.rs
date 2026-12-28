use crate::{
    domain::doctor::command,
    external::doctor::{self, Probes},
};

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Advice {
    pub models: Vec<String>,
    pub tools: Vec<String>,
    pub commands: Vec<Vec<String>>,
}

fn inspect(probes: Probes) -> Advice {
    let mut advice = Advice::default();
    doctor::inspect(probes, true, |_, check| {
        let item = check.result;
        if !item.changes.is_empty() {
            advice.models.extend(
                item.changes
                    .iter()
                    .map(|c| format!("- {}: {} → {}", c.key, c.current, c.model)),
            );
            advice.models.push(item.message);
        } else if !item.command.is_empty() {
            advice.tools.push(format!(
                "- {}: {}\n    $ {}",
                check.name,
                item.message,
                command(&item.command)
            ));
            advice.commands.push(item.command);
        }
        true
    });
    advice
}

use super::state;
use crate::external::popup::now;
use serde_json::json;

pub(crate) fn for_release(probes: Probes, id: &str, tag: &str) -> Advice {
    if let Some(advice) = cached(id, tag) {
        return advice;
    }
    let advice = inspect(probes);
    let record = json!({"at":now(),"identity":id,"sha":tag,"advice":advice});
    if record.to_string().len() <= 65536 {
        let _ = state::change(|data, _| {
            data["advisor"] = record;
            Ok(())
        });
    }
    advice
}

fn cached(id: &str, tag: &str) -> Option<Advice> {
    use std::os::unix::fs::MetadataExt;
    let path = state::folder().ok()?.join("update.json");
    let info = path.symlink_metadata().ok()?;
    if !info.is_file()
        || info.uid() != rustix::process::getuid().as_raw()
        || info.mode() & 0o777 != 0o600
    {
        return None;
    }
    let data = state::read(&path);
    let record = &data["advisor"];
    if !state::recent(&record["at"], 120.) || record["identity"] != id || record["sha"] != tag {
        return None;
    }
    serde_json::from_value(record["advice"].clone()).ok()
}
