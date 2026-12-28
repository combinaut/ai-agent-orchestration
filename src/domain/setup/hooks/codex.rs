use super::{Action, Event, Facts, event_commands};
use crate::domain::setup::HerdrHook;
use serde_json::json;

pub(in crate::domain::setup) fn sync(facts: &Facts, out: &mut Vec<Action>) {
    if let Ok(Some(_)) = guard(facts) {
        facts.write_with_backup(facts.layout.codex.join("hooks.json"), out);
    }
}

pub(crate) fn codex_command(exe: &std::path::Path) -> String {
    format!("{} guard --codex", super::quote(exe))
}

fn managed(cmd: &str) -> bool {
    super::legacy::launcher(cmd, &["--codex"]).is_some() || super::legacy::script(cmd).is_some()
}

pub(in crate::domain::setup) fn guard(facts: &Facts) -> Result<Option<String>, String> {
    if facts.links_only || !HerdrHook::Codex.enabled(&facts.settings) {
        return Ok(None);
    }
    let path = facts.layout.codex.join("hooks.json");
    let mut doc = super::settings(facts, &path)?;
    let commands = event_commands(&doc["hooks"], Event::Bash)
        .ok_or_else(|| format!("{}: invalid PreToolUse hooks", path.display()))?;
    let command = codex_command(&facts.layout.executable);
    let installed = commands.contains(&command.as_str());
    if installed && !super::legacy::refresh(&commands, &command, managed) {
        return Ok(None);
    }
    let groups = &mut doc["hooks"]["PreToolUse"];
    if groups.is_null() {
        *groups = json!([]);
    }
    let groups = groups
        .as_array_mut()
        .ok_or_else(|| format!("{}: expected an array", path.display()))?;
    super::legacy::prune(groups, &command, false, managed);
    if !installed {
        let hook = json!({"type":"command","command":command});
        groups.push(json!({"matcher":"Bash","hooks":[hook]}));
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    Ok(Some(format!("{text}\n")))
}
