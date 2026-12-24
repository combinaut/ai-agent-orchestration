//! Command-line tools for agent orchestration.

mod cli;
mod domain;
mod external;

pub use cli::run;

/// Runs the CLI with account and executable paths supplied by a test harness.
#[doc(hidden)]
pub fn run_setup_fixture(
    account_home: std::path::PathBuf,
    executable: std::path::PathBuf,
    args: impl IntoIterator<Item = std::ffi::OsString>,
) -> std::process::ExitCode {
    external::setup::service_home::inject(external::setup::service_home::Fixture {
        home: account_home,
        executable,
    });
    cli::dispatch(args)
}
pub use domain::agents::providers;
pub use domain::settings::Error as SettingsError;
pub use domain::todo;
pub use domain::usage::{Account, Cost, Pace, Provider, Quota, Response, UsageSnapshot, Window};
pub use external::paths;
mod tui;

#[cfg(test)]
fn test_store(path: &std::path::Path, default: bool) -> Box<dyn domain::settings::Store> {
    Box::new(external::settings::popup::FileStore {
        claude_settings: path.with_file_name("settings.json"),
        path: path.into(),
        coordinator: path.with_file_name("coordinator"),
        default,
    })
}
mod watchers;
