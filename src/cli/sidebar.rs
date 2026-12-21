use crate::external::sidebar::Session;
use std::{io, process::ExitCode};
#[derive(Clone, Copy, clap::ValueEnum)]
pub(super) enum Action {
    Up,
    Down,
    Apply,
    Start,
    Configure,
    Recover,
    #[value(hide = true)]
    Render,
}
fn dispatch(action: Action) -> io::Result<()> {
    let session = Session::open()?;
    let step = match action {
        Action::Up => -1,
        Action::Down => 1,
        Action::Apply => 0,
        Action::Start => return session.start(false),
        Action::Recover => return session.start(true),
        Action::Configure => return session.configure(),
        Action::Render => return session.render(),
    };
    session.apply(step).map(|_| ())
}
pub(super) fn run(action: Action) -> ExitCode {
    match dispatch(action) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => super::report_error(ExitCode::FAILURE, e),
    }
}
