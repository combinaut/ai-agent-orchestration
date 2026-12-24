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
