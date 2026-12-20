use std::fmt::Display;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod setup;

#[derive(Subcommand)]
enum Command {
    /// Preview installation changes.
    #[command(subcommand)]
    Setup(setup::Setup),
}

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    match Cli::try_parse() {
        Ok(Cli {
            command: Command::Setup(command),
        }) => match command.run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => report_error(error.exit_code(), error),
        },
        Err(error) => {
            if let Err(source) = error.print() {
                return report_error(ExitCode::FAILURE, source);
            }
            ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(1))
        }
    }
}

fn report_error(code: ExitCode, error: impl Display) -> ExitCode {
    eprintln!("orch: {error}");
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_keeps_command_status() {
        let status = report_error(ExitCode::from(73), "cannot create file");
        assert_eq!(status, ExitCode::from(73));
    }
}
