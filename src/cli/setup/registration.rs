use super::super::report_error;
use crate::{domain::setup::pr_tabs::Registration, external::settings};
use std::{
    env,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(clap::Subcommand)]
pub(super) enum Action {
    /// Register the PR tabs launcher in an existing Chrome profile directory.
    RegisterPrTabsHost {
        /// Chrome profile directory.
        #[arg(long)]
        chrome_dir: PathBuf,
        /// Path to the native host launcher.
        #[arg(long)]
        launcher: PathBuf,
        /// Path to the orch executable.
        #[arg(long)]
        orch_bin: PathBuf,
    },
}

pub(super) fn run(action: Action) -> ExitCode {
    let Action::RegisterPrTabsHost {
        chrome_dir,
        launcher,
        orch_bin,
    } = action;
    match register(&chrome_dir, launcher, &orch_bin) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_error(ExitCode::FAILURE, error),
    }
}

fn register(chrome_dir: &Path, launcher: PathBuf, orch_bin: &Path) -> Result<(), String> {
    if !chrome_dir.is_absolute() {
        return Err("Chrome directory path must be absolute".into());
    }
    if !chrome_dir.is_dir() {
        return Ok(());
    }
    let values = settings::values().map_err(|e| e.to_string())?;
    let config = env::var_os("ORCH_CONFIG")
        .filter(|s| !s.is_empty())
        .map(std::path::absolute)
        .transpose()
        .map_err(|e| e.to_string())?;
    let plan = Registration::plan(
        chrome_dir,
        launcher,
        orch_bin,
        &crate::external::setup::host_path(&values["ORCH_PATH"]),
        config.as_deref(),
    )?;
    let plan = match env::var_os("ORCH_HOME").filter(|s| !s.is_empty()) {
        Some(home) => plan.with_home(&std::path::absolute(home).map_err(|e| e.to_string())?)?,
        None => plan,
    };
    crate::external::setup::register(&plan).map_err(|e| e.to_string())
}
