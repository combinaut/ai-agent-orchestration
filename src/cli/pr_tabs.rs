mod frame;
mod log;

use super::report_error;
use crate::{domain::pr_tabs, external::pr_tabs::Host};
use serde_json::Value;
use std::{io, process::ExitCode};

#[derive(clap::Subcommand)]
pub(super) enum Action {
    /// Serve one Chrome native messaging request.
    Host,
}

pub(super) fn run(action: &Action) -> ExitCode {
    match action {
        Action::Host => {
            let request = frame::read(&mut io::stdin().lock());
            let reply = request.as_ref().map_or_else(
                |error| pr_tabs::error(error),
                |body| pr_tabs::reply(body, &Host),
            );
            match frame::write(&mut io::stdout().lock(), &reply) {
                Ok(()) => {
                    log::record(request.as_ref().unwrap_or(&Value::Null), &reply);
                    ExitCode::SUCCESS
                }
                Err(error) => report_error(ExitCode::FAILURE, error),
            }
        }
    }
}
