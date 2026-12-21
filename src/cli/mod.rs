use std::fmt::Display;
use std::process::ExitCode;

use clap::Parser;

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Print the resolved global settings.
    #[command(disable_help_flag = true)]
    Settings {
        #[arg(last = true)]
        files: Vec<String>,
    },
}

mod settings;

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    let mut args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|arg| arg == "settings") {
        args.insert(2, "--".into());
    }
    match Cli::try_parse_from(args) {
        Ok(Cli {
            command: Command::Settings { files },
        }) => settings::run(&files),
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
