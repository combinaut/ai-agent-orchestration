use super::{Context, Finding, PathBuf, variable};
use crate::{
    domain::{doctor::enabled, setup::Repair},
    external::setup::herdr_claude::{STATUS, Status, command, status},
};

impl Context {
    pub(super) fn herdr_claude(&self) -> Finding {
        if !enabled(&self.values, "claude") {
            return Finding::good("Claude is disabled.");
        }
        if self.values.get("ORCH_ENV").is_some_and(|env| env == "none") {
            return Finding::good("Herdr is disabled in setup.");
        }
        let dir = variable("CLAUDE_CONFIG_DIR")
            .and_then(|p| std::path::absolute(p).ok())
            .unwrap_or_else(|| self.home.join(".claude"));
        let bin = PathBuf::from(self.herdr());
        let state = self
            .run(command(&bin, &STATUS, &dir))
            .map_or(Status::Unavailable, |text| status(&text, &dir));
        let problem = match state {
            Status::Current => return Finding::good("Herdr’s Claude integration is current."),
            Status::Missing => "missing",
            Status::Outdated => "outdated",
            Status::Unavailable => "unverified",
        };
        Finding::bad(format!(
            "Herdr’s Claude integration is {problem}. Architects cannot hand over when their memory is full without a working hook."
        ))
        .with_repair(Repair::HerdrClaude)
    }
}
