use crate::external::legacy::{map, variable};
use std::process::ExitCode;

#[derive(clap::Subcommand)]
pub(super) enum Action {
    /// Index matching files on origin/main.
    Map { repo: Option<String> },
}
impl Action {
    pub(super) fn run(self) -> ExitCode {
        let Self::Map { repo } = self;
        let Some(repo) = repo
            .filter(|r| !r.is_empty())
            .or_else(|| variable("ORCH_LEGACY_MAP_REPO"))
        else {
            eprintln!("usage: legacy-map.sh <repo> (or set ORCH_LEGACY_MAP_REPO)");
            return ExitCode::FAILURE;
        };
        match map(&repo) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("legacy-map.sh: {e}");
                ExitCode::FAILURE
            }
        }
    }
}
