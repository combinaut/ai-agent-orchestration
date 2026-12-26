use super::{Action, Checkout, Error, Facts, stages};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Repair {
    Guards,
    Gemini,
    Codex,
    Watchers,
    HerdrClaude,
    HerdrCodex,
}
impl Repair {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Guards => "guards",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::Watchers => "watchers",
            Self::HerdrClaude => "herdr-claude",
            Self::HerdrCodex => "herdr-codex",
        }
    }
    pub(crate) const ALL: [Self; 6] = [
        Self::Guards,
        Self::Gemini,
        Self::Codex,
        Self::Watchers,
        Self::HerdrClaude,
        Self::HerdrCodex,
    ];
    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::Guards => "Replace obsolete guard scripts with orch guard",
            Self::Gemini => "Restore the Gemini plugin, guard, hooks and rule links",
            Self::Codex => "Restore Codex AGENTS.md and shared skill links",
            Self::HerdrCodex => "Install Herdr’s Codex integration",
            Self::HerdrClaude => "Install Herdr’s Claude integration",
            Self::Watchers => "Refresh, register and restart configured watcher services",
        }
    }
    pub(crate) fn plan(self, facts: &mut Facts) -> Result<Vec<Action>, Error> {
        if let Some(reason) = facts.refusal() {
            return Err(Error::Refused(reason));
        }
        if facts.checkout != Checkout::Current {
            return Err(Error::Refused(
                "Run setup to bring the installed clone up to date.".into(),
            ));
        }
        if self == Self::Watchers {
            if !facts.settings.services_enabled() || facts.units.migration_pending {
                return Err(Error::Refused(
                    "Watcher services are disabled or need migration. Check setup.".into(),
                ));
            }
            facts.settings.needs_write = true;
        }
        let [links, settings, _, services, rules] = stages(facts);
        let actions: Vec<_> = links
            .into_iter()
            .chain(settings)
            .chain(services)
            .chain(rules)
            .filter(|a| self.includes(facts, a))
            .collect();
        if actions.is_empty() {
            return Err(Error::Refused(
                "No safe setup steps available. Check overrides, ownership and rule markers."
                    .into(),
            ));
        }
        Ok(actions)
    }
    fn includes(self, facts: &Facts, action: &Action) -> bool {
        if self == Self::Guards {
            return guard_action(facts, action);
        }
        let (Action::Backup(path)
        | Action::Link(path, _)
        | Action::Write(path)
        | Action::Register(path)
        | Action::Restart(path)) = action
        else {
            return false;
        };
        let layout = &facts.layout;
        match self {
            Self::Codex => {
                path == &layout.codex.join("AGENTS.md")
                    || path == &layout.codex_rules()
                    || path.starts_with(layout.home.join(".agents/skills"))
                    || facts.shared_skills_alias && path.starts_with(layout.claude().join("skills"))
            }
            Self::Gemini => {
                path.starts_with(layout.plugin())
                    && !path.starts_with(layout.plugin().join("skills"))
            }
            Self::Guards | Self::HerdrClaude | Self::HerdrCodex => false,
            Self::Watchers => {
                watcher(path)
                    && (path.starts_with(layout.claude().join("coordinator/watchers/service"))
                        || path.starts_with(&facts.units.service_dir))
            }
        }
    }
}

fn watcher(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("orch.coord-watcher-"))
}

fn guard_action(facts: &Facts, action: &Action) -> bool {
    let (Action::Merge(path, super::hooks::Change::RefreshGuard(_))
    | Action::Backup(path)
    | Action::Write(path)) = action
    else {
        return false;
    };
    if !facts.layout.hook_file(path) && path != &facts.layout.plugin().join("hooks.json") {
        return false;
    }
    facts
        .content(path)
        .and_then(|s| serde_json::from_str(s).ok())
        .is_some_and(|doc| super::scripts(&doc, &facts.layout.home).next().is_some())
}
