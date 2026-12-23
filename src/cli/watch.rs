use crate::{
    paths::Paths,
    watchers::{self, Mode},
};
use std::{path::PathBuf, process::ExitCode};

#[derive(clap::Args)]
pub(super) struct Options {
    mode: Mode,
    #[arg(long)]
    scope: Option<String>,
    #[arg(long)]
    state_dir: Option<PathBuf>,
    /// Run one pass and exit.
    #[arg(long)]
    once: bool,
    #[arg(long, value_parser=clap::value_parser!(u64).range(1..=86400))]
    interval: Option<u64>,
    #[arg(long, hide = true)]
    scan: bool,
}

pub(super) fn run(opts: &Options) -> ExitCode {
    let Ok(paths) = Paths::from_env() else {
        eprintln!("orch watch: HOME required");
        return ExitCode::FAILURE;
    };
    let dir = opts.state_dir.clone().unwrap_or_else(|| {
        paths
            .claude
            .root()
            .join("coordinator/watchers/prod-context")
    });
    if !opts.scan
        && let Err(err) = crate::external::watch::log::cap(&paths.orch.logs("watchers"), opts.mode)
    {
        return super::report_error(ExitCode::from(err.status()), err);
    }
    let result = if opts.scan {
        watchers::pass(opts.mode, &dir, &paths)
    } else {
        watchers::run(
            opts.mode,
            &dir,
            opts.once || (opts.mode == Mode::Update && opts.interval.is_none()),
            opts.interval,
            opts.scope.as_deref(),
        )
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) if opts.scan && err.database_busy() => ExitCode::from(watchers::SCAN_BUSY_EXIT),
        Err(err) => {
            eprintln!("orch watch {}: {err}", opts.mode.name());
            ExitCode::from(err.status())
        }
    }
}
