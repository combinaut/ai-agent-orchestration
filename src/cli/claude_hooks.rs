use std::process::ExitCode;

pub(super) fn event() -> ExitCode {
    let _ = crate::external::agents::questions::hook();
    ExitCode::SUCCESS
}

pub(super) fn resume(session: &str) -> ExitCode {
    let _ = crate::external::agents::restore::wake(session);
    ExitCode::SUCCESS
}
