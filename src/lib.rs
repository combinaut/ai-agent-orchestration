//! Command-line tools for agent orchestration.

mod cli;
mod domain;
mod external;

pub use cli::run;
pub use external::paths;
