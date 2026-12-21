const USAGE_ERROR: u8 = 2;
const CANNOT_CREATE: u8 = 73;
mod todo;
use std::fmt::Display;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod doctor;
mod legacy;
mod setup;
mod update;

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check for a release or install it.
    Update {
        #[command(subcommand)]
        action: Option<update::Action>,
    },
    /// Respond to the current Herdr quota alert.
    Quota {
        /// Display the alert on this terminal.
        #[arg(long)]
        popup: bool,
    },
    /// Collect provider readings.
    Watch {
        #[command(subcommand)]
        command: Watch,
    },
    /// Open AI usage or print weekly usage and closed session costs.
    #[command(disable_help_flag = true)]
    Usage {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },

    #[command(flatten)]
    Todo(todo::Command),
    #[command(hide = true)]
    DoctorBatch,
    /// Inspect the installation and suggest fixes.
    Doctor(doctor::Args),
    /// Map legacy files or scan a pull request.
    Legacy {
        #[command(subcommand)]
        action: legacy::Action,
    },
    /// Install, update, repair or preview the kit.
    Setup(setup::Setup),
    /// Open an interactive terminal popup.
    Popup {
        #[command(subcommand)]
        page: Popup,
    },
    /// Print the resolved global settings.
    #[command(disable_help_flag = true)]
    Settings {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        files: Vec<String>,
    },
}

#[derive(Subcommand)]
enum Popup {
    /// Review release notes, model advice and tool upgrades.
    Update {
        #[arg(long)]
        demo: bool,
    },
    /// Edit global settings.
    Settings,
}

#[derive(clap::Subcommand)]
enum Watch {
    /// Check once for an update popup or a due reminder.
    Update,
    /// Refresh the shared usage cache.
    #[command(disable_help_flag = true)]
    Usage {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}
mod settings;
mod usage;

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    let command = match Cli::try_parse() {
        Ok(cli) => cli.command,
        Err(error) => {
            if let Err(source) = error.print() {
                return report_error(ExitCode::FAILURE, source);
            }
            return ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(1));
        }
    };
    match command {
        Command::Popup {
            page: Popup::Update { demo },
        } => panel(crate::tui::update::run(demo)),
        Command::Watch {
            command: Watch::Update,
        } => panel(crate::external::update::state::watch().map(|()| ExitCode::SUCCESS)),
        Command::Update { action } => panel(update::run(action)),
        Command::Quota { .. } => panel(crate::tui::quota::run()),
        Command::Todo(command) => command.run().unwrap_or_else(|error| todo::report(&error)),
        Command::DoctorBatch => crate::external::doctor::batch::run(),
        Command::Doctor(args) => args.run(),
        Command::Legacy { action } => action.run(),
        Command::Popup {
            page: Popup::Settings,
        } => popup(),
        Command::Watch {
            command: Watch::Usage { args },
        } => usage::watch(&args),
        Command::Usage { args } => trailing(&args, usage::run),
        Command::Settings { files } => {
            if std::env::args_os().nth(2).is_some_and(|arg| arg == "--") {
                return settings::run(&std::env::args().skip(2).collect::<Vec<_>>());
            }
            settings::run(&files)
        }
        Command::Setup(command) => command
            .run()
            .unwrap_or_else(|error| report_error(ExitCode::FAILURE, error)),
    }
}

fn trailing(args: &[String], run: fn(&[String]) -> ExitCode) -> ExitCode {
    // Clap consumes a leading separator even for trailing arguments.
    if std::env::args_os().nth(2).is_some_and(|arg| arg == "--") {
        return run(&std::env::args().skip(2).collect::<Vec<_>>());
    }
    run(args)
}

fn report_error(code: ExitCode, error: impl Display) -> ExitCode {
    eprintln!("orch: {error}");
    code
}

fn popup() -> ExitCode {
    match crate::external::settings::popup::FileStore::open() {
        Ok((store, draft)) => crate::tui::settings::run(Box::new(store), draft),
        Err(error) => report_error(ExitCode::from(crate::SettingsError::STATUS), error),
    }
}
fn panel(result: std::io::Result<ExitCode>) -> ExitCode {
    result.unwrap_or_else(|e| report_error(ExitCode::FAILURE, e))
}
fn open(name: &str) -> ExitCode {
    panel(crate::external::popup::open(name).map(|()| ExitCode::SUCCESS))
}
fn interactive() -> bool {
    use std::io::{self, IsTerminal};
    io::stdin().is_terminal() && io::stdout().is_terminal()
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
