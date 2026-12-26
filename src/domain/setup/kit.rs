use super::{
    Action, Facts, HerdrHook, Repair,
    hooks::{self, Change},
    links, rules,
};
use crate::domain::doctor::{Check, Finding};
use std::{collections::BTreeMap, path::Path};

pub(crate) fn problem(name: &str, reason: &str) -> Check {
    Check {
        name: name.into(),
        hint: String::new(),
        result: Finding::refresh(format!("{reason}. Run orch setup.")),
    }
}

impl Facts {
    pub(crate) fn check_herdr(&self, checks: &mut Vec<Check>) {
        if let Some(reason) = self.herdr_refusal() {
            checks.push(Check {
                name: "Herdr version".into(),
                hint: String::new(),
                result: Finding::bad(reason),
            });
            return;
        }
        if let Some((path, _)) = &self.integration.keys {
            checks.push(problem(
                "Herdr settings",
                &format!("Herdr keys need setup in {}", path.display()),
            ));
        }
        let mut actions = Vec::new();
        super::plugins(self, &mut actions);
        let missing = actions
            .iter()
            .filter_map(|action| match action {
                Action::Plugin(path) => path.file_name()?.to_str(),
                _ => None,
            })
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            checks.push(problem(
                "Herdr plugins",
                &format!("Missing or changed plugin links: {}", missing.join(", ")),
            ));
        }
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
    if let Some(reason) = hooks::claude_refusal(facts) {
        checks.push(invalid("Claude Bash guard", &reason));
        return;
    }
    let mut actions = Vec::new();
    hooks::merge(facts, &mut actions);
    for action in actions {
        let Action::Merge(_, change) = action else {
            continue;
        };
        let (name, reason) = match change {
            Change::ClaudeEvent(event, matcher) => {
                checks.push(event_problem(event, matcher, &change));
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
            Change::Allow(_) => ("Claude permissions", "Claude is missing a kit permission"),
        };
        if !checks.iter().any(|check| check.name == name) {
            checks.push(problem(name, reason));
        }
    }
}

mod rules_check;
pub(crate) use rules_check::check_rules;

fn invalid(name: &str, reason: &str) -> Check {
    Check {
        name: name.into(),
        hint: String::new(),
        result: Finding::bad(format!("{reason}. Fix the file, then run orch setup.")),
    }
}

fn codex(facts: &Facts, checks: &mut Vec<Check>) {
    let name = "Codex Bash guard";
    match hooks::codex::guard(facts) {
        Ok(None) => (),
        Ok(Some(_)) => checks.push(problem(name, "The Bash guard is off for Codex")),
        Err(reason) => checks.push(invalid(name, &reason)),
    }
}

pub(crate) fn check_command_rules(facts: &Facts, checks: &mut Vec<Check>) {
    if let Some(reason) = rules::codex_rules::refusal(facts) {
        checks.push(invalid("Codex command rules", &reason));
        return;
    }
    if !HerdrHook::Codex.enabled(&facts.settings) {
        return;
    }
    let mut actions = Vec::new();
    rules::codex_rules::sync(facts, &mut actions, &mut BTreeMap::new());
    if actions.contains(&Action::Write(facts.layout.codex_rules())) {
        let mut check = problem(
            "Codex command rules",
            "Codex needs its command rules in orch.rules",
        );
        check.result = check.result.with_repair(Repair::Codex);
        checks.push(check);
    }
}

impl Facts {
    pub(crate) fn check_links(&self, checks: &mut Vec<Check>, gemini: bool) {
        let mut actions = Vec::new();
        links::sync(self, &mut actions);
        let mut skills = BTreeMap::new();
        for action in actions {
            let Action::Link(path, _) = action else {
                continue;
            };
            let Some(name) = self.link_name(&path, gemini) else {
                continue;
            };
            if let Some(parent) = path.parent().filter(|p| p.ends_with("skills")) {
                skills
                    .entry(parent.to_owned())
                    .or_insert_with(Vec::new)
                    .push(name);
                continue;
            }
            checks.push(problem(
                &name,
                &format!("The link for {name} is missing or changed"),
            ));
        }
        for (parent, names) in skills {
            checks.push(self.skill_problem(&parent, &names));
        }
    }

    fn skill_problem(&self, parent: &Path, names: &[String]) -> Check {
        let name = parent
            .strip_prefix(&self.layout.home)
            .unwrap_or(parent)
            .display()
            .to_string();
        let mut check = problem(
            &name,
            &format!("Missing or changed skill links: {}", names.join(", ")),
        );
        if parent.starts_with(self.layout.home.join(".agents/skills")) {
            check.result = check.result.with_repair(Repair::Codex);
        }
        check
    }

    fn link_name(&self, path: &Path, gemini: bool) -> Option<String> {
        let home = &self.layout.home;
        let claude = HerdrHook::Claude.enabled(&self.settings);
        let codex = HerdrHook::Codex.enabled(&self.settings);
        let shared = path.starts_with(home.join(".agents/skills")) && codex;
        let personal = path.starts_with(self.layout.claude()) && claude;
        let plugin = path.starts_with(self.layout.plugin()) && gemini;
        let command = path.starts_with(home.join(".local/bin")) && (claude || codex);
        if shared || personal || command || plugin {
            return Some(path.strip_prefix(home).ok()?.display().to_string());
        }
        None
    }
}

fn event_problem(event: &str, matcher: &str, change: &Change) -> Check {
    let scope = if matcher.is_empty() { "event" } else { matcher };
    let name = format!("Claude {event} {scope}");
    problem(
        &name,
        &format!(
            "Claude is missing the {} hook",
            change.to_string().trim_end_matches(" || true")
        ),
    )
}
