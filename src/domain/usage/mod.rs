mod accounts;
mod alerts;
mod cache;
mod codex;
mod gemini;
mod ledger;
pub(crate) mod pace;
mod quota;
mod samples;
mod snapshot;
mod summary;
#[cfg(test)]
mod tests;
mod window;

pub use accounts::Account;
pub(crate) use cache::Cache;
pub(crate) use codex::Rollouts;
pub use ledger::Cost;
pub(crate) use ledger::ledger;
pub(crate) use quota::POLL_SECONDS;
pub use quota::{Quota, Response};
pub(crate) use samples::Samples;
pub use snapshot::UsageSnapshot;
pub(crate) use summary::{line, sample_line};
pub use window::{Pace, Window};

/// Usage sources in overview order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Provider {
    /// Claude Code status readings.
    Claude,
    /// Codex account limits.
    Codex,
    /// AGY quota groups.
    Gemini,
}

impl Provider {
    /// Providers in display order.
    pub const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Gemini];
    pub(crate) fn enabled(names: &str) -> Vec<Self> {
        Self::ALL
            .into_iter()
            .filter(|p| names.split(',').any(|name| name == p.name()))
            .collect()
    }

    /// Cache key.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
        }
    }
}
pub(crate) const FRESH: f64 = 21_600.;
const FIVE: f64 = 18_000.;
const WEEK: f64 = 604_800.;

const FIVE_HOUR: &str = "5-hour";
pub(crate) const WEEKLY: &str = "Weekly";
