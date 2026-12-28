use super::{Check, Facts, HerdrHook, Repair, invalid, problem, rules};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

fn skipped_rules(facts: &Facts) -> BTreeMap<PathBuf, String> {
    let mut skipped = facts.skipped_rules();
    let agents = facts.layout.codex.join("AGENTS.md");
    let personal_with_rules = facts.instructions.shared_personal
        && facts
            .content(&agents)
            .is_some_and(|text| text.contains(facts.instructions.snippet.trim()));
    if facts.instructions.shared_claude || personal_with_rules {
        skipped.remove(&agents);
    } else if facts.instructions.shared_personal {
        let reason = "AGENTS.md points to a personal Claude rule without the current kit rules. Replace the link with a regular file";
        skipped.insert(agents, reason.into());
    }
    if let Some(reason) = rules::codex_rules::refusal(facts) {
        skipped.insert(facts.layout.codex_rules(), reason);
    }
    skipped
}

pub(crate) fn check_rules(facts: &Facts, checks: &mut Vec<Check>, gemini: bool) {
    let writes = rules::sync(facts, &mut Vec::new());
    let skipped = skipped_rules(facts);
    for path in writes
        .keys()
        .filter(|p| !skipped.contains_key(*p))
        .chain(skipped.keys())
    {
        if path == &facts.layout.codex_rules()
            && let Some(reason) = skipped.get(path)
        {
            checks.push(invalid("Codex command rules", reason));
            continue;
        }
        let logical = facts.instruction(path);
        let Some((name, repair)) = rule_check(facts, logical.as_deref().unwrap_or(path), gemini)
        else {
            continue;
        };
        if let Some(reason) = skipped.get(path) {
            checks.push(invalid(&name, reason));
            continue;
        }
        let mut check = problem(&name, &format!("{} needs setup", path.display()));
        if let Some(repair) = repair {
            check.result = check.result.with_repair(repair);
        }
        checks.push(check);
    }
}

fn rule_check(facts: &Facts, path: &Path, gemini: bool) -> Option<(String, Option<Repair>)> {
    let layout = &facts.layout;
    if path.starts_with(layout.plugin()) && gemini {
        let name = if path.ends_with("hooks.json") {
            "Gemini guard".into()
        } else {
            path.display().to_string()
        };
        return Some((name, Some(Repair::Gemini)));
    }
    if path.starts_with(&layout.codex) && HerdrHook::Codex.enabled(&facts.settings) {
        let name = if path == layout.codex_rules() {
            "Codex command rules"
        } else {
            "Codex AGENTS.md"
        };
        return Some((name.into(), Some(Repair::Codex)));
    }
    if path.starts_with(layout.claude()) && HerdrHook::Claude.enabled(&facts.settings) {
        return Some(("Claude rules".into(), Some(Repair::Claude)));
    }
    None
}
