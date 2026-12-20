mod slot;

use std::ffi::OsString;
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
    #[command(disable_help_flag = true)]
    Slot {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
}

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "__slot-exec") {
        return ExitCode::from(crate::external::machine::exec_job(
            &args.collect::<Vec<_>>(),
        ));
    }
    let command = match Cli::try_parse() {
        Ok(cli) => cli.command,
        Err(error) => return parse_error(&error),
    };
    let result = match command {
        Command::Slot { args } => slot::run(args),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(error) => report_error(error.exit_code(), error),
    }
}

fn parse_error(error: &clap::Error) -> ExitCode {
    if let Err(source) = error.print() {
        return report_error(1, format_args!("orch: {source}"));
    }
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(1))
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
