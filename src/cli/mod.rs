mod github;
mod open_work;
mod pane;
mod sweep;
mod worker;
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
    /// Inspect open workspaces and repositories.
    #[command(subcommand)]
    OpenWork(open_work::Action),
    /// Coordinate GitHub CLI requests.
    #[command(subcommand)]
    Github(github::Github),
    /// Manage panes.
    #[command(subcommand)]
    Pane(pane::Pane),
    /// Manage workers.
    #[command(subcommand)]
    Worker(worker::Worker),
    /// Publish or answer worker signals.
    #[command(subcommand)]
    Signal(signal::Signal),
    /// Print the resolved global settings.
    #[command(disable_help_flag = true)]
    Settings {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        files: Vec<String>,
    },
}

mod agy;
mod settings;
mod signal;

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    if let Some(status) = agy::entry() {
        return status;
    }
    if let Some(status) = github::entry() {
        return status;
    }
    dispatch()
}
fn dispatch() -> ExitCode {
    match Cli::try_parse() {
        Ok(Cli {
            command: Command::Sweep(sweep::Sweep::Check(check)),
        }) => check.execute().map_or_else(
            |e| report_error(ExitCode::FAILURE, one_line(&e.to_string())),
            |()| ExitCode::SUCCESS,
        ),
        Ok(Cli {
            command: Command::OpenWork(action),
        }) => open_work::run(action),
        Ok(Cli {
            command: Command::Github(action),
        }) => github::run(action),
        Ok(Cli {
            command: Command::Pane(action),
        }) => status("orch pane", pane::run(&action)),
        Ok(Cli {
            command: Command::Signal(action),
        }) => status("orch-signal", signal::run(action)),
        Ok(Cli {
            command: Command::Worker(action),
        }) => status(&action.label(), worker::run(&action)),
        Ok(Cli {
            command: Command::Settings { files },
        }) => {
            // Clap consumes a leading separator even for trailing arguments.
            if std::env::args_os().nth(2).is_some_and(|arg| arg == "--") {
                return settings::run(&std::env::args().skip(2).collect::<Vec<_>>());
            }
            settings::run(&files)
        }
        Err(error) => parse_error(&error),
    }
}

fn status(name: &str, result: crate::domain::agents::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{name}: {e}");
            ExitCode::from(e.status())
        }
    }
}
fn report_error(code: ExitCode, error: impl Display) -> ExitCode {
    eprintln!("orch: {error}");
    code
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
fn parse_error(error: &clap::Error) -> ExitCode {
    if error.use_stderr()
        && Cli::command()
            .ignore_errors(true)
            .try_get_matches()
            .is_ok_and(|m| m.subcommand_name() == Some("sweep"))
    {
        let usage = error
            .to_string()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        return report_error(ExitCode::FAILURE, one_line(&usage));
    }
    if let Err(source) = error.print() {
        return report_error(ExitCode::FAILURE, source);
    }
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(1))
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
