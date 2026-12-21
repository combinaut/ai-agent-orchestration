mod gate;
mod github;
mod open_work;
mod pane;
mod pr_tabs;
mod reviews;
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
    Reviews(reviews::Reviews),
    #[command(subcommand)]
    Gate(gate::Gate),
    #[command(subcommand)]
    Sweep(sweep::Sweep),
    /// Inspect open workspaces and repositories.
    #[command(subcommand)]
    OpenWork(open_work::Action),
    /// Coordinate GitHub CLI requests.
    #[command(subcommand)]
    Github(github::Github),
    /// Serve Chrome PR tabs.
    #[command(subcommand)]
    PrTabs(pr_tabs::Action),
    /// Manage panes.
    #[command(subcommand)]
    Pane(pane::Pane),
    /// Manage workers.
    #[command(subcommand)]
    Worker(worker::Worker),
    /// Apply installation actions.
    #[command(subcommand)]
    Setup(setup::Action),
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
mod setup;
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
    let action = match Cli::try_parse() {
        Ok(cli) => cli.command,
        Err(error) => return parse_error(&error),
    };
    match action {
        Command::Reviews(args) => reviews::run(&args),
        Command::Gate(action) => gate::run(&action),
        Command::Sweep(action) => sweep::run(&action),
        Command::OpenWork(action) => open_work::run(action),
        Command::Github(action) => github::run(action),
        Command::PrTabs(action) => pr_tabs::run(&action),
        Command::Pane(action) => status("orch pane", pane::run(&action)),
        Command::Setup(action) => setup::run(action),
        Command::Signal(action) => status("orch-signal", signal::run(action)),
        Command::Worker(action) => status(&action.label(), worker::run(&action)),
        Command::Settings { files } => {
            // Clap consumes a leading separator even for trailing arguments.
            if std::env::args_os().nth(2).is_some_and(|arg| arg == "--") {
                return settings::run(&std::env::args().skip(2).collect::<Vec<_>>());
            }
            settings::run(&files)
        }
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
