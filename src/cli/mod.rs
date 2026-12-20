mod slot;

use std::fmt::Display;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Shares the machine's places for heavy jobs
    #[command(subcommand)]
    Slot(slot::SlotCommand),
}

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    match Cli::try_parse() {
        Ok(Cli { command }) => match command {
            Command::Slot(command) => match slot::run(&command) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => report_error(error.exit_code(), error),
            },
        },
        Err(error) => {
            if let Err(source) = error.print() {
                return report_error(1, format_args!("orch: {source}"));
            }
            ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(1))
        }
    }
}

/// Prints the error's own text, which names the command, and returns its status.
fn report_error(code: u8, error: impl Display) -> ExitCode {
    eprintln!("{error}");
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_keeps_command_status() {
        let status = report_error(73, "cannot create file");
        assert_eq!(status, ExitCode::from(73));
    }
}
