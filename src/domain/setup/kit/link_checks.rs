use super::{Action, Check, Facts, HerdrHook, Repair, repairable};
use crate::domain::setup::links;
use std::{collections::BTreeMap, path::Path};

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
            checks.push(repairable(
                &name,
                &format!("The link for {name} is missing or changed"),
                Repair::Links,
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
        repairable(
            &name,
            &format!("Missing or changed skill links: {}", names.join(", ")),
            Repair::Links,
        )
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
