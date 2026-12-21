//! Command-line tools for agent orchestration.

mod cli;
mod domain;
mod external;

pub use cli::run;
pub use domain::agents::providers;
pub use domain::settings::Error as SettingsError;
pub use external::paths;
mod watchers;
