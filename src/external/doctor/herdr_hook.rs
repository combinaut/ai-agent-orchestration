use super::{Context, Finding, PathBuf, variable};
use crate::{
    domain::{
        doctor::enabled,
        setup::{HerdrHook, Repair},
    },
    external::setup::herdr_hook::{STATUS, Status, command, status},
};

impl Context {
    pub(super) fn herdr_hook(&self, hook: HerdrHook) -> Finding {
        let (name, repair, consequence) = match hook {
            HerdrHook::Claude => (
                "Claude",
                Repair::HerdrClaude,
                "Architects cannot hand over when their memory is full without a working hook.",
            ),
            HerdrHook::Codex => (
                "Codex",
                Repair::HerdrCodex,
                "Codex workers get no warning when their memory is full.",
            ),
        };
        if !enabled(&self.values, hook.provider()) {
            return Finding::good(format!("{name} is disabled."));
        }
        if self.values.get("ORCH_ENV").is_some_and(|env| env == "none") {
            return Finding::good("Herdr is disabled in setup.");
        }
        let problem = match self.hook_status(hook) {
            Status::Current => {
                return Finding::good(format!("Herdr’s {name} integration is current."));
            }
            Status::Missing => "missing",
            Status::Outdated => "outdated",
            Status::Unavailable => "unverified",
        };
        Finding::bad(format!(
            "Herdr’s {name} integration is {problem}. {consequence}"
        ))
        .with_repair(repair)
    }
    fn hook_status(&self, hook: HerdrHook) -> Status {
        let dir = match hook {
            HerdrHook::Codex => self.codex.clone(),
            HerdrHook::Claude => variable("CLAUDE_CONFIG_DIR")
                .and_then(|p| std::path::absolute(p).ok())
                .unwrap_or_else(|| self.home.join(".claude")),
        };
        let bin = PathBuf::from(self.herdr());
        self.run(command(&bin, &STATUS, &dir, hook))
            .map_or(Status::Unavailable, |text| status(&text, &dir, hook))
    }
}

impl Context {
    pub(super) fn guards(&self) -> Finding {
        let claude =
            variable("CLAUDE_CONFIG_DIR").map_or_else(|| self.home.join(".claude"), PathBuf::from);
        let mut missing = vec![];
        for path in [
            claude.join("settings.json"),
            self.codex.join("hooks.json"),
            self.home
                .join(".gemini/config/plugins/ai-agent-orchestration/hooks.json"),
        ] {
            let Some(doc) = std::fs::read(&path)
                .ok()
                .and_then(|data| serde_json::from_slice(&data).ok())
            else {
                continue;
            };
            missing.extend(
                crate::domain::setup::scripts(&doc, &self.home)
                    .filter(|script| matches!(script.try_exists(), Ok(false)))
                    .map(|script| {
                        format!("{} references missing {}", path.display(), script.display())
                    }),
            );
        }
        if missing.is_empty() {
            return Finding::good("No missing guard scripts found.");
        }
        Finding::bad(missing.join(". ")).with_repair(Repair::Guards)
    }
}
