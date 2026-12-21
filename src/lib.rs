//! Command-line tools for agent orchestration.

mod cli;
mod domain;
mod external;

pub use cli::run;
pub use domain::agents::providers;
pub use domain::settings::Error as SettingsError;
pub use domain::todo;
pub use domain::usage::{Account, Cost, Pace, Provider, Quota, Response, UsageSnapshot, Window};
pub use external::paths;
mod tui;

#[cfg(test)]
fn test_store(path: &std::path::Path, default: bool) -> Box<dyn domain::settings::Store> {
    Box::new(external::settings::popup::FileStore {
        path: path.into(),
        coordinator: path.with_file_name("coordinator"),
        default,
    })
}
mod watchers;
