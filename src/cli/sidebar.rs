use crate::external::sidebar::Session;
use std::process::ExitCode;
#[derive(Clone, Copy, clap::ValueEnum)]
pub(super) enum Action {
    Up,
    Down,
    Apply,
}
pub(super) fn run(action: Action) -> ExitCode {
    let step = match action {
        Action::Up => -1,
        Action::Down => 1,
        Action::Apply => 0,
    };
    match Session::open().and_then(|s| s.apply(step).map(|_| ())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => super::report_error(ExitCode::FAILURE, e),
    }
}
