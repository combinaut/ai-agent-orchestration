mod sweep;
use std::fmt::Display;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand)]
enum Command {
    #[command(subcommand)]
    Sweep(sweep::Sweep),
}

fn one_line(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_control() {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return parse_error(&error),
    };
    let Command::Sweep(sweep::Sweep::Check(check)) = cli.command;
    match check.execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_error(error.exit_code(), one_line(&error.to_string())),
    }
}

fn parse_error(error: &clap::Error) -> ExitCode {
    if error.use_stderr()
        && Cli::command()
            .ignore_errors(true)
            .try_get_matches()
            .is_ok_and(|m| m.subcommand_name() == Some("sweep"))
    {
        let error = crate::domain::reviews::Error::Usage(one_line(error.to_string().trim()));
        return report_error(error.exit_code(), error);
    }
    if let Err(source) = error.print() {
        return report_error(ExitCode::FAILURE, source);
    }
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(1))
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
