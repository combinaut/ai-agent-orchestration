use std::fmt::Display;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod doctor;
mod legacy;
mod setup;

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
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
    /// Edit global settings.
    Settings,
}

mod settings;

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    match Cli::try_parse() {
        Ok(Cli {
            command: Command::Doctor(args),
        }) => args.run(),
        Ok(Cli {
            command: Command::Legacy { action },
        }) => action.run(),
        Ok(Cli {
            command: Command::Popup {
                page: Popup::Settings,
            },
        }) => popup(),
        Ok(Cli {
            command: Command::Settings { files },
        }) => {
            // Clap consumes a leading separator even for trailing arguments.
            if std::env::args_os().nth(2).is_some_and(|arg| arg == "--") {
                return settings::run(&std::env::args().skip(2).collect::<Vec<_>>());
            }
            settings::run(&files)
        }
        Ok(Cli {
            command: Command::Setup(command),
        }) => match command.run() {
            Ok(code) => code,
            Err(error) => report_error(ExitCode::FAILURE, error),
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

fn popup() -> ExitCode {
    match crate::external::settings::popup::FileStore::open() {
        Ok((store, draft)) => crate::tui::settings::run(Box::new(store), draft),
        Err(error) => report_error(ExitCode::from(crate::SettingsError::STATUS), error),
    }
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
