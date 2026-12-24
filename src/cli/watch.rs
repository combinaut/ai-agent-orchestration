use crate::{
    paths::Paths,
    watchers::{self, Mode},
};
use std::{path::PathBuf, process::ExitCode};

#[derive(clap::Args)]
pub(super) struct Options {
    /// Watcher job to run.
    mode: Mode,
    /// GitHub search qualifier for the PR watcher.
    #[arg(long)]
    scope: Option<String>,
    /// Directory for watcher state and heartbeats.
    #[arg(long)]
    state_dir: Option<PathBuf>,
    /// Run one pass and exit (default for update without --interval). Cycle and check run one batch.
    #[arg(long)]
    once: bool,
    /// Repeat on an interval by default. Cycle and check always run one batch.
    #[arg(long = "loop", conflicts_with = "once")]
    repeat: bool,
    /// Seconds between passes (1..=86400).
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
    if !opts.scan
        && let Err(err) = crate::external::watch::log::cap(&paths.orch.logs("watchers"), opts.mode)
    {
        return super::report_error(ExitCode::from(err.status()), err);
    }
    if opts.mode == Mode::Usage && !opts.scan {
        return run_usage(opts);
    }
    let dir = opts.state_dir.clone().unwrap_or_else(|| {
        paths
            .claude
            .root()
            .join("coordinator/watchers/prod-context")
    });
    finish(opts, run_watcher(opts, &dir, &paths))
}

fn run_usage(opts: &Options) -> ExitCode {
    let _lock = match opts.state_dir.as_deref() {
        Some(dir) => match crate::external::watch::lock(dir, "usage") {
            Ok(lock) => Some(lock),
            Err(err) => return finish(opts, Err(err)),
        },
        None => None,
    };
    let interval = std::time::Duration::from_secs(opts.interval.unwrap_or(60));
    match crate::external::usage::watch(!opts.once, interval, opts.state_dir.as_deref()) {
        Ok(code) => ExitCode::from(code),
        Err(err) => super::report_error(ExitCode::from(super::CANNOT_CREATE), err),
    }
}

fn run_watcher(opts: &Options, dir: &std::path::Path, paths: &Paths) -> watchers::Result<()> {
    if opts.scan {
        return watchers::pass(opts.mode, dir, paths);
    }
    let once = opts.once || (opts.mode == Mode::Update && opts.interval.is_none() && !opts.repeat);
    watchers::run(opts.mode, dir, once, opts.interval, opts.scope.as_deref())
}

fn finish(opts: &Options, result: watchers::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) if opts.scan && err.database_busy() => ExitCode::from(watchers::SCAN_BUSY_EXIT),
        Err(err) => {
            eprintln!("orch watch {}: {err}", opts.mode.name());
            ExitCode::from(err.status())
        }
    }
}
