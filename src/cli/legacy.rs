use crate::external::{legacy::map, variable};
use std::process::ExitCode;

#[derive(clap::Subcommand)]
pub(super) enum Action {
    /// Classify added lines against the PR base.
    Scan {
        /// Pull request number and optional owner/repo.
        args: Vec<String>,
    },
    /// Index matching files on origin/main.
    Map {
        /// Local Git clone directory (defaults to `ORCH_LEGACY_MAP_REPO`).
        #[arg(value_name = "CLONE_DIR")]
        repo: Option<String>,
    },
}
impl Action {
    pub(super) fn run(self) -> ExitCode {
        let repo = match self {
            Self::Map { repo } => repo,
            Self::Scan { args } => return scan(&args),
        };
        let Some(repo) = repo
            .filter(|r| !r.is_empty())
            .or_else(|| variable("ORCH_LEGACY_MAP_REPO"))
        else {
            eprintln!("usage: orch legacy map <clone-dir> (or set ORCH_LEGACY_MAP_REPO)");
            return ExitCode::FAILURE;
        };
        match map(&repo) {
            Ok(()) => ExitCode::SUCCESS,
            Err(crate::domain::legacy::Error::Process { code, message }) => {
                eprintln!("{message}");
                ExitCode::from(code)
            }
            Err(e) => {
                eprintln!("orch legacy map: {e}");
                ExitCode::FAILURE
            }
        }
    }
}

fn scan(args: &[String]) -> ExitCode {
    let values = match crate::external::settings::resolved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("ERROR: {e}");
            return ExitCode::from(super::USAGE_ERROR);
        }
    };
    let repo = args.get(1).unwrap_or(&values["ORCH_WATCHERS_PRIMARY_REPO"]);
    if !(1..=2).contains(&args.len()) || repo.is_empty() {
        eprintln!("usage: orch legacy scan <pr-number> [repo] (or set watchers.primary_repo)");
        return ExitCode::from(super::USAGE_ERROR);
    }
    match crate::external::legacy::scan(repo, &args[0], &values["ORCH_LEGACY_READS_MAX"]) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("legacy-scan failed: {:.200}", e.to_string());
            ExitCode::FAILURE
        }
    }
}
