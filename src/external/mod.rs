pub(crate) mod agents;
mod claude_session;
pub(crate) mod doctor;
pub(crate) mod files;
pub(crate) mod git;
pub(crate) mod github;
pub(crate) mod guard;
mod inbox;
pub(crate) mod legacy;
pub(crate) mod machine;
mod native_message;
pub(crate) mod open_work;
pub mod paths;
pub(crate) mod popup;
pub(crate) mod pr_tabs;
pub(crate) mod publish;
pub(crate) mod questions;
mod quota_probe;
pub(crate) mod reviews;
pub(crate) mod settings;
pub(crate) mod setup;
pub(crate) mod sidebar;
pub(crate) mod status_file;
pub(crate) mod statusline;
pub(crate) mod todo;
pub(crate) mod transcripts;
pub(crate) mod update;
pub(crate) mod usage;
pub(crate) mod watch;

pub(crate) fn variable(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|s| !s.is_empty())
}

fn now() -> f64 {
    std::time::SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs_f64()
}
#[cfg(feature = "remote")]
pub(crate) mod remote;
