mod ledger;
mod samples;
mod summary;
mod window;
pub(crate) use ledger::ledger;
pub(crate) use samples::Samples;
pub(crate) use summary::line;
pub(crate) use window::Window;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Provider {
    Claude,
    Codex,
    Gemini,
}

impl Provider {
    pub(crate) const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Gemini];
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
        }
    }
}
pub(crate) const FRESH: f64 = 21_600.;
mod cache;
mod codex;
mod gemini;
pub(crate) use cache::Cache;
pub(crate) use codex::Rollouts;
const FIVE: f64 = 18000.;
const WEEK: f64 = 604_800.;
mod alerts;
mod quota;
pub use quota::{Quota, Response};
#[cfg(test)]
mod tests;
