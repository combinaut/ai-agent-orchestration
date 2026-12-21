use std::fmt::Display;
use std::process::ExitCode;

use clap::Parser;

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

mod guard;
#[derive(clap::Subcommand)]
enum Action {
    /// Check a Bash hook event from standard input.
    Guard(guard::Options),
}

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    match Cli::try_parse() {
        Ok(Cli {
            command: Action::Guard(opts),
        }) => guard::run(opts),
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
