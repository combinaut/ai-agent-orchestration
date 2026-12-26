use super::{
    Action, Facts, HerdrHook, Repair,
    hooks::{self, Change},
    links, rules,
};
use crate::domain::doctor::{Check, Finding};
use std::{collections::BTreeMap, path::Path};

fn problem(name: &str, reason: &str) -> Check {
    Check {
        name: name.into(),
        hint: String::new(),
        result: Finding::bad(format!("{reason}. Run orch setup.")),
    }
}

pub(crate) fn kit_checks(facts: &Facts, checks: &mut Vec<Check>) {
    if HerdrHook::Claude.enabled(&facts.settings) {
        claude(facts, checks);
    }
    if HerdrHook::Codex.enabled(&facts.settings) {
        codex(facts, checks);
    }
}

fn claude(facts: &Facts, checks: &mut Vec<Check>) {
    let mut actions = Vec::new();
    hooks::merge(facts, &mut actions);
    for action in actions {
        let Action::Merge(_, change) = action else {
            continue;
        };
        let (name, reason) = match change {
            Change::ClaudeEvent(event, matcher) => {
                let scope = if matcher.is_empty() { "event" } else { matcher };
                let name = format!("Claude {event} {scope}");
                checks.push(problem(
                    &name,
                    &format!("Claude is missing the {change} hook"),
                ));
                continue;
            }
            Change::Guard(_) | Change::RefreshGuard(_) => {
                ("Claude Bash guard", "The Bash guard is off for Claude")
            }
            Change::Session => (
                "Claude SessionStart",
                "Claude is missing the SessionStart update hook",
            ),
            Change::Status | Change::RefreshStatus => {
                ("Claude status line", "The Claude status line needs setup")
            }
            Change::Allow(_) => continue,
        };
        checks.push(problem(name, reason));
    }
}

fn codex(facts: &Facts, checks: &mut Vec<Check>) {
    if !matches!(hooks::codex::guard(facts), Ok(None)) {
        checks.push(problem(
            "Codex Bash guard",
            "The Bash guard is off for Codex",
        ));
    }
    let mut actions = Vec::new();
    rules::codex_rules::sync(facts, &mut actions, &mut BTreeMap::new());
    if actions.contains(&Action::Write(facts.layout.codex_rules())) {
        checks.push(problem(
            "Codex command rules",
            "Codex needs its command rules in orch.rules",
        ));
    }
}

impl Facts {
    pub(crate) fn check_links(&self, checks: &mut Vec<Check>) {
        let mut actions = Vec::new();
        links::sync(self, &mut actions);
        for action in actions {
            let Action::Link(path, _) = action else {
                continue;
            };
            let Some(name) = self.link_name(&path) else {
                continue;
            };
            let mut check = problem(&name, &format!("The link for {name} is missing or changed"));
            if path.starts_with(self.layout.home.join(".agents/skills")) {
                check.result = check.result.with_repair(Repair::Codex);
            }
            checks.push(check);
        }
    }

    fn link_name(&self, path: &Path) -> Option<String> {
        let home = &self.layout.home;
        let claude = HerdrHook::Claude.enabled(&self.settings);
        let codex = HerdrHook::Codex.enabled(&self.settings);
        let shared = path.starts_with(home.join(".agents/skills")) && codex;
        let personal = path.starts_with(self.layout.claude().join("skills")) && claude;
        let command = path.starts_with(home.join(".local/bin")) && (claude || codex);
        if shared || personal || command {
            return Some(path.strip_prefix(home).ok()?.display().to_string());
        }
        None
    }
}
